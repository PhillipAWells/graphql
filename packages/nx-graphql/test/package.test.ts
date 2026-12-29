import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const at = (path: string) => new URL(`../${path}`, import.meta.url);
const read = (path: string) => JSON.parse(readFileSync(at(path), 'utf8')) as Record<string, unknown>;

describe('executors.json', () => {
	const { executors } = read('executors.json') as { executors: Record<string, { implementation: string; schema: string }> };
	const { files } = read('package.json') as { files: string[] };

	it.each(Object.entries(executors))('%s points at files that are packed', (_name, { implementation, schema }) => {
		for (const path of [implementation, schema]) expect(files).toContain(path.split('/')[1]);
		expect(existsSync(at(schema))).toBe(true);
		expect(existsSync(at(`${implementation.replace('./dist/', 'src/')}.ts`))).toBe(true);
	});
});
