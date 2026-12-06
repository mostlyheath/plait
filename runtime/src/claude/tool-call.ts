import { clipHead } from '../text.ts';
import { mcpName } from './approval.ts';

/** Each string in persisted tool arguments; a whole written file does not belong in the call row. */
const ARGUMENT_LIMIT = 8192;
type Loose = Record<string, unknown>;
const text = (value: unknown) => typeof value === 'string' ? value : '';
const clipArgument = (value: unknown) => typeof value === 'string' && value.length > ARGUMENT_LIMIT ? `${clipHead(value, ARGUMENT_LIMIT)}…` : value;

/** The row name and arguments the desktop knows: `command` reads `command`, the others read `path`. */
export function toolCall(name: string, input: Loose): { name: string; arguments: unknown } {
  const path = text(input.file_path) || text(input.notebook_path) || text(input.path);
  switch (name) {
    case 'Bash': return { name: 'command', arguments: { command: clipArgument(text(input.command)), ...(input.description ? { description: clipArgument(input.description) } : {}) } };
    case 'Edit': case 'MultiEdit': case 'NotebookEdit': return { name: 'edit', arguments: { path, tool: name } };
    case 'Write': return { name: 'write', arguments: { path, bytes: Buffer.byteLength(text(input.content)) } };
    case 'Read': return { name: 'read', arguments: { path, ...(input.offset !== undefined ? { offset: input.offset } : {}), ...(input.limit !== undefined ? { limit: input.limit } : {}) } };
    case 'WebFetch': return { name: 'web_fetch', arguments: { url: clipArgument(text(input.url)) } };
    case 'WebSearch': return { name: 'web_search', arguments: { query: clipArgument(text(input.query)) } };
  }
  const mcp = mcpName(name);
  const args: Loose = {};
  for (const [key, value] of Object.entries(input).slice(0, 64)) args[key] = clipArgument(value);
  return { name: mcp ? `mcp:${mcp.server}/${mcp.tool}` : name, arguments: args };
}
