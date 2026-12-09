import { pathToFileURL } from 'node:url';

if (process.argv[2] === 'credential') {
  process.stdout.write(JSON.stringify(Object.keys(process.env).filter(name => name.startsWith('PLAIT_')).sort()));
} else {
  const { hostExecutable, preparePrivateProcess } = await import('../../src/host-process.ts');
  const [modulePath, script] = process.argv.slice(2);
  const { resolveConfigValue } = await import(pathToFileURL(modulePath).href) as {
    resolveConfigValue(value: string, env: NodeJS.ProcessEnv): string | undefined;
  };
  preparePrivateProcess();
  // Pi's real credential resolver runs this through execSync with no env option.
  const output = resolveConfigValue(`!${JSON.stringify(process.execPath)} ${JSON.stringify(script)} credential`, {});
  process.stdout.write(JSON.stringify({
    credentialNames: JSON.parse(output ?? '[]') as string[],
    publicValue: process.env.PLAIT_TEST_PUBLIC ?? null,
    host: hostExecutable() ?? null,
  }));
}