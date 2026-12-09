// The host passes a few private values to this process at startup. Keep them
// out of process.env, which Pi credential commands and other request-time
// helpers inherit, while retaining them for Plait's own child-launch boundaries.
export type HostStartup = {
  hostExecutable?: string;
  lockFd?: string;
  notifyFd?: string;
  backgroundSocket?: string;
  runnerStore?: string;
  runnerId?: string;
};

const PRIVATE_NAMES = new Set([
  'PLAIT_LOCK_FD', 'PLAIT_NOTIFY_FD', 'PLAIT_BACKGROUND_SOCKET',
  'PLAIT_RUNNER_STORE', 'PLAIT_RUNNER_ID',
]);
const PRIVATE_PREFIXES = ['PLAIT_HOST_', 'PLAIT_RUNNER_FD_'];

let captured: HostStartup | undefined;

export function privateProcessName(name: string): boolean {
  return PRIVATE_NAMES.has(name) || PRIVATE_PREFIXES.some(prefix => name.startsWith(prefix));
}

export function preparePrivateProcess(): HostStartup {
  const current: HostStartup = {
    hostExecutable: process.env.PLAIT_HOST_EXE,
    lockFd: process.env.PLAIT_LOCK_FD,
    notifyFd: process.env.PLAIT_NOTIFY_FD,
    backgroundSocket: process.env.PLAIT_BACKGROUND_SOCKET,
    runnerStore: process.env.PLAIT_RUNNER_STORE,
    runnerId: process.env.PLAIT_RUNNER_ID,
  };
  // A host can embed the runtime before its launch environment is final. Fill
  // only values that were absent then; never replace the startup boundary.
  captured = {
    hostExecutable: captured?.hostExecutable ?? current.hostExecutable,
    lockFd: captured?.lockFd ?? current.lockFd,
    notifyFd: captured?.notifyFd ?? current.notifyFd,
    backgroundSocket: captured?.backgroundSocket ?? current.backgroundSocket,
    runnerStore: captured?.runnerStore ?? current.runnerStore,
    runnerId: captured?.runnerId ?? current.runnerId,
  };
  for (const name of Object.keys(process.env)) {
    if (privateProcessName(name)) delete process.env[name];
  }
  return captured;
}

function value(name: string, saved: string | undefined): string | undefined {
  return process.env[name] ?? saved;
}

export function hostExecutable(): string | undefined {
  return value('PLAIT_HOST_EXE', captured?.hostExecutable);
}

export function inheritedLockFd(): string | undefined {
  return value('PLAIT_LOCK_FD', captured?.lockFd);
}

export function inheritedNotifyFd(): string | undefined {
  return value('PLAIT_NOTIFY_FD', captured?.notifyFd);
}

export function withoutPrivateProcess(env: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const clean: NodeJS.ProcessEnv = {};
  for (const [name, item] of Object.entries(env)) {
    if (item !== undefined && !privateProcessName(name)) clean[name] = item;
  }
  return clean;
}