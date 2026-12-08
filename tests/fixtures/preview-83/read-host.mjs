import { readFileSync } from 'node:fs';
import { fixtureTime, visitHost } from './test/support/preview-83.ts';
Date.now = () => fixtureTime;
await visitHost(process.argv[2], 'rollback', JSON.parse(readFileSync(process.argv[3], 'utf8')));
