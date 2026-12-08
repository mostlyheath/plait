import { chmod, stat } from 'node:fs/promises';
import type { AuthPrompt, LoginOptions, Models, Provider } from '@earendil-works/pi-ai';
import { HostError, PROTOCOL_VERSIONS, fail } from './protocol.ts';
import { SignIns } from './sign-in.ts';
import type { SignInLimits } from './sign-in.ts';
import { addEndpoint, checkEndpoint, readEndpoints, removeEndpoint, renderEndpoints, updateEndpoint, writeEndpoints } from './endpoints.ts';
import type { EndpointFile } from './endpoints.ts';
import { shellValuesUsed } from './provider-environment.ts';

/** One complete, immutable view of Pi's providers. A reload builds a new one and swaps it in. */
export type Registry = {
  models: Models;
  /** Pi loaded it with an error, such as a models.json it could not parse; a reload does not publish it. */
  problem?: boolean;
  /** Providers with usable authentication, as the model catalog reports them. */
  authenticated: Set<string>;
  /** Which providers have a credential in Pi's store, and of what type. Never the credential. */
  stored(): Promise<Map<string, 'api_key' | 'oauth'>>;
  /** Resolves when credential writes already started, such as a token refresh, are on disk. */
  settle(): Promise<void>;
};
export type ProviderSource = {
  /**
   * Reads Pi's files again. A reload passes a deadline; host startup does not. `login` is the
   * login shell's environment the new registry resolves provider keys with, and only it.
   */
  load(signal?: AbortSignal, login?: Record<string, string>): Promise<Registry>;
  /** Provider IDs that ship with Pi. Any other provider is a custom endpoint from models.json. */
  builtin: ReadonlySet<string>;
  /** Pi's models.json. Absent when this host cannot edit custom endpoints. */
  modelsPath?: string;
  /** Pi's credential file, kept owner-only after every write. */
  authPath?: string;
  loginOptions?: LoginOptions;
  /** Runs the account's login shell, which may take seconds; undefined when it cannot be read. */
  readEnvironment?(): Promise<Record<string, string> | undefined>;
};
/** A login-shell read, numbered when it started so a slower, older read cannot win. */
type Reading = { ticket: number; env: Record<string, string> };
/** What a reload replaces. `Runtime` has this shape. */
export type RegistryHolder = { models: Models; authenticated: Set<string>; runUsesEndpoint?(id: string): boolean };

export type ProviderView = {
  id: string; name: string; kind: 'builtin' | 'custom'; authenticated: boolean;
  credential: 'none' | 'sign_in' | 'api_key' | 'external';
  model_count: number;
  sign_in: { name: string; subscription: boolean } | null;
  api_key: { name: string } | null;
  endpoint: { base_url: string | null; api: string | null; model_ids: string[] } | null;
};

const operations: Record<string, { required: string[]; optional: string[] }> = {
  reload_providers: { required: [], optional: [] },
  list_providers: { required: [], optional: [] },
  start_sign_in: { required: ['provider'], optional: ['method'] },
  sign_in_status: { required: ['sign_in_id'], optional: [] },
  answer_sign_in: { required: ['sign_in_id', 'input'], optional: [] },
  cancel_sign_in: { required: ['sign_in_id'], optional: [] },
  set_provider_key: { required: ['provider', 'key'], optional: [] },
  sign_out_provider: { required: ['provider'], optional: [] },
  add_endpoint: { required: ['id', 'name', 'base_url', 'model_ids'], optional: ['key'] },
  update_endpoint: { required: ['id'], optional: ['name', 'base_url', 'model_ids', 'key'] },
  remove_endpoint: { required: ['id'], optional: [] },
  check_endpoint: { required: [], optional: ['id', 'base_url', 'key'] },
};
type Request = Record<string, unknown> & { op: string };

/** Every Pi call made for a request ends well inside the host's 20 second sidecar deadline. */
const PI_DEADLINE_MS = 5000;
const DETACHED_SHELL_KEY = 'This provider\'s key comes from your shell; detached runs can\'t use it yet. Turn off detached runs or set the key on the host.';
const SECRET_LIMIT = 8192;
const CONTROL = /[\u0000-\u001f\u007f]/;

// Messages name the field and never repeat its value: a field can hold a key or a pasted code.
// Values are trimmed first because pasted text often ends with a newline.
function text(request: Request, key: string, limit: number, empty = false): string {
  const value = typeof request[key] === 'string' ? (request[key] as string).trim() : undefined;
  if (value === undefined || (!empty && !value)) fail('invalid_request', `${key} must be a ${empty ? '' : 'nonempty '}string.`);
  if (Buffer.byteLength(value) > limit || CONTROL.test(value)) fail('invalid_request', `${key} is too long or contains control characters.`);
  return value;
}
const optional = (request: Request, key: string, limit: number) => request[key] === undefined ? undefined : text(request, key, limit);
const identifier = (request: Request, key: string) => {
  const value = text(request, key, 128);
  if (!/^[A-Za-z0-9_-]{1,128}$/.test(value)) fail('invalid_request', `Invalid ${key}.`);
  return value;
};

function endpointUrl(value: string): string {
  const url = URL.canParse(value) ? new URL(value) : undefined;
  if (!url || (url.protocol !== 'http:' && url.protocol !== 'https:')) fail('invalid_request', 'base_url must be an http or https URL.');
  // A key belongs in the credential store, not in a URL that is listed and saved in models.json.
  if (url.username || url.password || /[?#]/.test(value)) fail('invalid_request', 'base_url must not contain a user name, password, query, or fragment.');
  return value;
}

function modelIds(request: Request): string[] {
  const value = request.model_ids;
  const valid = Array.isArray(value) && value.length >= 1 && value.length <= 200
    && value.every(id => typeof id === 'string' && id.trim() === id && id.length >= 1 && id.length <= 256 && !CONTROL.test(id))
    && new Set(value).size === value.length;
  if (!valid) fail('invalid_request', 'model_ids must be 1 to 200 distinct model IDs of at most 256 characters.');
  return value as string[];
}

function same(next: Record<string, string>, current: Record<string, string> | undefined): boolean {
  if (!current) return false;
  const keys = Object.keys(next);
  return keys.length === Object.keys(current).length && keys.every(key => current[key] === next[key]);
}

/** The base URL as shown to a client: no user name, password, query, or fragment. */
function displayUrl(value: string | undefined): string | null {
  if (!value || !URL.canParse(value)) return null;
  const url = new URL(value);
  return url.origin + url.pathname;
}

/**
 * Pi resolves a stored key as a template: a leading `!` runs a shell command and `$NAME` reads
 * the environment. A key from the socket is always a literal, so both are escaped.
 */
export function literalKey(key: string): string {
  const escaped = key.replace(/\$/g, () => '$$');
  return escaped.startsWith('!') ? `$${escaped}` : escaped;
}

class Unsupported extends Error {}

function validate(input: unknown): Request {
  const request = input as Request;
  const { required, optional: extra } = operations[request.op];
  const allowed = [...required, ...extra, 'protocol_version'];
  if (Object.keys(request).some(key => key !== 'op' && !allowed.includes(key)) || required.some(key => request[key] === undefined)) {
    fail('invalid_request', 'Unknown operation or field.');
  }
  if (request.protocol_version !== undefined && !(PROTOCOL_VERSIONS as readonly unknown[]).includes(request.protocol_version)) {
    fail('invalid_request', 'Unsupported protocol_version.');
  }
  if (Buffer.byteLength(JSON.stringify(request)) > 65000) fail('invalid_request', 'Request is too large.');
  return request;
}

/** Provider sign-in for the host: reload, list, subscription sign-in, API keys, and custom endpoints. */
export class Providers {
  private registry: Registry;
  private readonly holder: RegistryHolder;
  private readonly source: ProviderSource;
  readonly signIns: SignIns;
  private reloading: Promise<void> = Promise.resolve();
  private endpointEdits: Promise<void> = Promise.resolve();
  private readonly endpointUses = new Map<string, number>();
  private closed = false;
  // The login environment the current registry resolves keys with; it is replaced only with the registry.
  private environment?: Record<string, string>;
  private started = 0;
  private newest = 0;
  /** Counts published registries, so a client can tell its catalog is older than the host's. */
  revision = 0;
  /** Called after a registry is published; the runtime wakes workspace watchers with it. */
  published?: () => void;
  // Runs that started before a reload keep their registry; its credential writes still settle at shutdown.
  private readonly retired: Registry[] = [];

  constructor(holder: RegistryHolder, source: ProviderSource, registry: Registry, limits: Partial<SignInLimits> = {}) {
    this.holder = holder; this.source = source; this.registry = registry;
    this.signIns = new SignIns(limits);
  }

  handles(input: unknown): boolean {
    return typeof input === 'object' && input !== null && !Array.isArray(input)
      && typeof (input as Request).op === 'string' && Object.hasOwn(operations, (input as Request).op);
  }

  async handle(input: unknown): Promise<unknown> {
    const request = validate(input);
    switch (request.op) {
      case 'reload_providers': return this.reloadRequest();
      case 'list_providers': return { providers: await this.list() };
      case 'start_sign_in': return { sign_in: await this.startSignIn(text(request, 'provider', 128), optional(request, 'method', 64)) };
      case 'sign_in_status': return { sign_in: this.signIns.status(identifier(request, 'sign_in_id')) };
      case 'answer_sign_in': return { sign_in: await this.signIns.answer(identifier(request, 'sign_in_id'), text(request, 'input', SECRET_LIMIT, true)) };
      case 'cancel_sign_in': return { sign_in: this.signIns.cancel(identifier(request, 'sign_in_id')) };
      case 'set_provider_key': return { provider: await this.setKey(text(request, 'provider', 128), text(request, 'key', SECRET_LIMIT)) };
      case 'sign_out_provider': return { provider: await this.signOut(text(request, 'provider', 128)) };
      case 'add_endpoint': return { provider: await this.serializeEndpoint(() => this.addEndpoint(request)) };
      case 'update_endpoint': return { provider: await this.serializeEndpoint(() => this.updateEndpoint(request)) };
      case 'remove_endpoint': return { removed: await this.serializeEndpoint(() => this.removeEndpoint(text(request, 'id', 128))) };
      default: return this.checkEndpoint(request);
    }
  }

  private serializeEndpoint<T>(work: () => T | Promise<T>): Promise<T> {
    const result = this.endpointEdits.then(work);
    this.endpointEdits = result.then(() => {}, () => {});
    return result;
  }

  /** Share the edit queue only for registration so an edit can report busy while the request runs. */
  async usingEndpoint<T>(id: string, use: () => Promise<T>): Promise<T> {
    if (this.source.builtin.has(id)) return use();
    await this.serializeEndpoint(() => { this.endpointUses.set(id, (this.endpointUses.get(id) ?? 0) + 1); });
    try { return await use(); }
    finally {
      const remaining = this.endpointUses.get(id)! - 1;
      if (remaining) this.endpointUses.set(id, remaining);
      else this.endpointUses.delete(id);
    }
  }

  private requireUnused(id: string): void {
    if (this.endpointUses.has(id) || this.holder.runUsesEndpoint?.(id)) {
      fail('busy', 'A run is using this endpoint. Wait for it to finish or stop it, then change the address.');
    }
  }

  /**
   * Builds a complete registry, then replaces the models and the authenticated set in one
   * synchronous step. Reloads run one after another so the last one requested is the one kept.
   */
  reload(reading?: Reading): Promise<void> {
    const next = this.reloading.then(() => this.swap(reading));
    this.reloading = next.catch(() => {});
    return next;
  }

  /**
   * After startup: the host service lacks the login shell's variables, so read them once in
   * the background and reload only if they changed. Failure keeps the registry the host
   * started with.
   */
  async adoptEnvironment(): Promise<void> {
    const reading = await this.readEnvironment();
    if (typeof reading !== 'object' || this.closed) return;
    const next = this.reloading.then(() => this.closed || same(reading.env, this.environment) ? undefined : this.swap(reading));
    this.reloading = next.catch(() => {});
    await this.reloading;
  }

  /**
   * Reads the login shell. Reads can overlap and finish out of order; one that finishes after
   * a newer read succeeded is dropped, so it cannot restore a rotated or removed key.
   */
  private async readEnvironment(): Promise<Reading | 'failed' | undefined> {
    if (!this.source.readEnvironment) return undefined;
    const ticket = ++this.started;
    const env = await this.source.readEnvironment().catch(() => undefined);
    if (!env) return 'failed';
    if (ticket < this.newest) return undefined;
    this.newest = ticket;
    return { ticket, env };
  }

  /**
   * `reload_providers`: a failed shell read keeps the last environment and still reloads, and
   * the reply says so, since a key rotated in the shell is not yet in use. Older clients ignore it.
   */
  private async reloadRequest() {
    const reading = await this.readEnvironment();
    await this.reload(typeof reading === 'object' ? reading : undefined);
    const providers = await this.list();
    return reading === 'failed' ? { providers, warning: 'login_environment_unavailable' } : { providers };
  }

  /** The login environment goes into the new registry, so both are published together or not at all. */
  private async swap(reading?: Reading): Promise<void> {
    const environment = reading?.env ?? this.environment;
    const registry = await this.source.load(AbortSignal.timeout(PI_DEADLINE_MS), environment).catch(() => fail('internal', 'Providers could not be reloaded. The previous list is still in use.'));
    if (registry.problem) fail('conflict', 'Pi reported an error in models.json or a provider. The previous list is still in use.');
    this.retired.push(this.registry);
    if (this.retired.length > 8) this.retired.shift();
    this.registry = registry; this.environment = environment;
    this.holder.models = registry.models; this.holder.authenticated = registry.authenticated;
    this.revision += 1;
    this.published?.();
  }

  /**
   * Why a detached run of `providerId` cannot start, or undefined. Detached runners resolve keys
   * from the host environment only, so a credential that uses a login-shell value here, or one
   * whose lookup failed, would become a different credential there.
   */
  async detachedRunProblem(providerId: string): Promise<string | undefined> {
    const models = this.registry.models;
    try {
      const values = await shellValuesUsed(() => models.getAuth(providerId, { signal: AbortSignal.timeout(PI_DEADLINE_MS) }));
      return Object.keys(values).length > 0 ? DETACHED_SHELL_KEY : undefined;
    } catch {
      // A store that cannot be read is not a shell key; say what to check instead.
      return 'The host could not read this provider’s credential. Check the provider in Settings and retry the detached run.';
    }
  }

  /** The provider list, for `list_providers` and for any reply that later wants to include it. */
  async list(): Promise<ProviderView[]> {
    const stored = await this.registry.stored();
    return this.registry.models.getProviders().map(provider => this.view(provider, stored));
  }

  async close(): Promise<void> {
    this.closed = true;
    await this.signIns.close();
    await this.endpointEdits;
    await this.reloading;
    await Promise.allSettled([this.registry, ...this.retired].map(registry => registry.settle()));
  }

  private view(provider: Provider, stored: Map<string, 'api_key' | 'oauth'>): ProviderView {
    const authenticated = this.registry.authenticated.has(provider.id);
    const kept = stored.get(provider.id);
    const models = provider.getModels();
    const custom = !this.source.builtin.has(provider.id);
    return {
      id: provider.id, name: provider.name.slice(0, 256), kind: custom ? 'custom' : 'builtin', authenticated,
      // `external` is an environment variable, a key in models.json, or ambient cloud credentials.
      credential: kept === 'oauth' ? 'sign_in' : kept === 'api_key' ? 'api_key' : authenticated ? 'external' : 'none',
      model_count: models.length,
      sign_in: provider.auth.oauth ? { name: provider.auth.oauth.name, subscription: provider.auth.oauth.isSubscription === true } : null,
      api_key: provider.auth.apiKey?.login ? { name: provider.auth.apiKey.name } : null,
      endpoint: custom ? { base_url: displayUrl(provider.baseUrl), api: models[0]?.api ?? null, model_ids: models.map(model => model.id) } : null,
    };
  }

  private provider(id: string): Provider {
    const provider = this.registry.models.getProvider(id);
    if (!provider) fail('not_found', 'Unknown provider.');
    return provider;
  }

  private async one(id: string): Promise<ProviderView> {
    return this.view(this.provider(id), await this.registry.stored());
  }

  /** After a credential write: keep Pi's credential file owner-only, then show the new state. */
  private async credentialChanged(): Promise<void> {
    const path = this.source.authPath;
    if (path) {
      const mode = await stat(path).then(info => info.mode, () => undefined);
      if (mode !== undefined && (mode & 0o077) !== 0) await chmod(path, 0o600);
    }
    await this.reload();
  }

  private async startSignIn(id: string, method: string | undefined) {
    const provider = this.provider(id);
    if (!provider.auth.oauth) fail('invalid_request', 'This provider has no sign-in. Set an API key instead.');
    const models = this.registry.models;
    return this.signIns.start(id, method,
      interaction => models.login(id, 'oauth', interaction, this.source.loginOptions),
      () => this.credentialChanged());
  }

  private async setKey(id: string, key: string): Promise<ProviderView> {
    if (!this.provider(id).auth.apiKey?.login) fail('invalid_request', 'This provider does not take an API key.');
    // Pi queues credential changes per provider; an unfinished sign-in would hold the queue.
    await this.signIns.cancelProvider(id);
    const stored = literalKey(key);
    const answer = (prompt: AuthPrompt) => prompt.type === 'secret' ? Promise.resolve(stored) : Promise.reject(new Unsupported());
    try {
      await this.registry.models.login(id, 'api_key', { signal: AbortSignal.timeout(PI_DEADLINE_MS), prompt: answer, notify() {} });
    } catch (error) {
      if (error instanceof Unsupported) fail('invalid_request', 'This provider needs more than one API key value. Configure it in Pi.');
      // Pi reports a saved key whose in-place refresh failed; the reload below replaces that refresh.
      if ((error as Error | undefined)?.name !== 'CredentialSynchronizationError') fail('internal', 'The API key could not be stored.');
    }
    await this.credentialChanged();
    return this.one(id);
  }

  private async signOut(id: string): Promise<ProviderView> {
    this.provider(id);
    await this.forget(id);
    await this.credentialChanged();
    return this.one(id);
  }

  private async forget(id: string): Promise<void> {
    await this.signIns.cancelProvider(id);
    try { await this.registry.models.logout(id, { signal: AbortSignal.timeout(PI_DEADLINE_MS) }); } catch (error) {
      if ((error as Error | undefined)?.name !== 'CredentialSynchronizationError') fail('internal', 'The stored credential could not be removed.');
    }
  }

  private modelsPath(): string {
    if (!this.source.modelsPath) fail('invalid_request', 'This host cannot edit custom endpoints.');
    return this.source.modelsPath;
  }

  /**
   * Writes models.json, reloads, and checks that Pi now reports what was asked for. Pi drops
   * every custom provider when the file fails its schema, so a rejected write is undone.
   */
  private async commit(file: EndpointFile, accepted: () => boolean): Promise<void> {
    const next = renderEndpoints(file);
    await writeEndpoints(file, next);
    try {
      await this.reload();
      if (!accepted()) fail('conflict', 'Pi did not accept the endpoint, so models.json was put back. Check the file for other errors.');
    } catch (error) {
      await writeEndpoints(file, file.text, next).then(() => this.reload()).catch(() => {});
      throw error instanceof HostError ? error : new HostError('internal', 'The endpoint could not be loaded, so models.json was put back.');
    }
  }

  private lists(id: string, models: string[] | undefined): boolean {
    const provider = this.registry.models.getProvider(id);
    const listed = new Set(provider?.getModels().map(model => model.id));
    return provider !== undefined && (models ?? []).every(model => listed.has(model));
  }

  private async addEndpoint(request: Request): Promise<ProviderView> {
    const id = text(request, 'id', 64);
    if (!/^[a-z0-9][a-z0-9._-]{0,63}$/.test(id)) fail('invalid_request', 'id must be 1 to 64 lowercase letters, digits, dots, hyphens, or underscores.');
    const change = { name: text(request, 'name', 128), baseUrl: endpointUrl(text(request, 'base_url', 2048)), modelIds: modelIds(request) };
    const key = request.key === undefined ? undefined : text(request, 'key', SECRET_LIMIT);
    if (this.source.builtin.has(id) || this.registry.models.getProvider(id)) fail('conflict', 'A provider with that ID already exists.');
    const file = await readEndpoints(this.modelsPath());
    addEndpoint(file, id, change);
    // A credential left in auth.json under this ID belongs to an earlier server, and Pi would
    // use it before the new entry's key; it goes before the entry is published.
    if ((await this.registry.stored()).has(id)) await this.forget(id);
    await this.commit(file, () => this.lists(id, change.modelIds));
    return key === undefined ? this.one(id) : this.setKey(id, key);
  }

  private async updateEndpoint(request: Request): Promise<ProviderView> {
    const id = this.custom(text(request, 'id', 128));
    const name = optional(request, 'name', 128);
    const baseUrl = request.base_url === undefined ? undefined : endpointUrl(text(request, 'base_url', 2048));
    const models = request.model_ids === undefined ? undefined : modelIds(request);
    const key = request.key === undefined ? undefined : text(request, 'key', SECRET_LIMIT);
    if (name === undefined && baseUrl === undefined && models === undefined) return key === undefined ? this.one(id) : this.setKey(id, key);
    const file = await readEndpoints(this.modelsPath());
    const moved = updateEndpoint(file, id, { name, baseUrl, modelIds: models }, () => this.requireUnused(id));
    if (!moved) {
      await this.commit(file, () => this.lists(id, models));
      return key === undefined ? this.one(id) : this.setKey(id, key);
    }
    // A stored credential is bound to its server. The old one goes before the new address is
    // written, and a replacement is stored only after it, so no failure leaves a key at the
    // wrong server: at worst the endpoint has no key, and the person enters it again.
    await this.forget(id);
    await this.commit(file, () => this.lists(id, models));
    return key === undefined ? this.one(id) : this.setKey(id, key);
  }

  private async removeEndpoint(value: string): Promise<string> {
    const id = this.custom(value);
    this.requireUnused(id);
    const file = await readEndpoints(this.modelsPath());
    removeEndpoint(file, id);
    // The key goes first: a listed endpoint without its key is visible, an orphaned key is not.
    await this.forget(id);
    await this.commit(file, () => !this.registry.models.getProvider(id));
    return id;
  }

  private custom(id: string): string {
    if (this.source.builtin.has(id)) fail('invalid_request', 'Built-in providers are not custom endpoints.');
    return id;
  }

  private async checkEndpoint(request: Request) {
    if ((request.id === undefined) === (request.base_url === undefined) || (request.key !== undefined && request.id !== undefined)) {
      fail('invalid_request', 'Send either id, or base_url with an optional key.');
    }
    if (request.base_url !== undefined) {
      const key = request.key === undefined ? undefined : text(request, 'key', SECRET_LIMIT);
      return checkEndpoint(endpointUrl(text(request, 'base_url', 2048)), key === undefined ? {} : { authorization: `Bearer ${key}` });
    }
    const id = this.custom(text(request, 'id', 128));
    return this.usingEndpoint(id, () => this.checkSavedEndpoint(id));
  }

  private async checkSavedEndpoint(id: string) {
    const provider = this.provider(id);
    // The saved endpoint is checked with its saved key; neither is sent back.
    const auth = await this.registry.models.getAuth(provider.id, { signal: AbortSignal.timeout(PI_DEADLINE_MS) }).catch(() => undefined);
    const baseUrl = auth?.auth.baseUrl ?? provider.baseUrl;
    if (!baseUrl || !URL.canParse(baseUrl)) fail('conflict', 'This endpoint has no usable base URL.');
    const headers: Record<string, string> = {};
    if (auth?.auth.apiKey) headers.authorization = `Bearer ${auth.auth.apiKey}`;
    for (const [name, value] of Object.entries(auth?.auth.headers ?? {})) if (typeof value === 'string') headers[name.toLowerCase()] = value;
    return checkEndpoint(baseUrl, headers);
  }
}
