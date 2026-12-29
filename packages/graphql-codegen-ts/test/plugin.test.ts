import { buildSchema, parse } from 'graphql';
import { describe, expect, it } from 'vitest';

import { plugin, validate } from '../src/index.js';
import { DOCUMENTS, run, SCHEMA, typeCheck } from './helpers.js';

const schema = buildSchema(SCHEMA);
const generate = (source: string, config: Record<string, unknown> = {}) => plugin(schema, [{ document: parse(source) }], config);

const USAGE = `
import type { ApolloClient } from '@apollo/client';
import { ApolloWrapper } from './generated.js';

declare const client: ApolloClient;
const api = new ApolloWrapper(client);

export async function use(): Promise<string | undefined> {
	const me = await api.queries.Me();
	await api.queries.Messages();
	await api.queries.Messages({ first: 1 });
	const found = await api.queries.getMessage({ id: '1' });
	await api.mutations.delete({ input: { text: 'x', color: 'RED' } });
	api.subscriptions.Posted().subscribe((result) => result.data?.messagePosted.text);
	api.subscriptions.Posted({ color: 'BLUE' });
	const text: string | undefined = found.data?.message?.text;
	return text ?? me.data?.me;
}
`;

describe('generated wrapper', () => {
	it('matches the snapshot', () => {
		expect(generate(DOCUMENTS)).toMatchSnapshot();
	});

	it.each(['none', 'all', 'ignore'])('type checks in strict mode with errorPolicy %s', async (errorPolicy) => {
		const generated = await run(DOCUMENTS, { errorPolicy });
		expect(typeCheck({ 'generated.ts': generated, 'usage.ts': USAGE })).toEqual([]);
	});

	it.each([
		['api.queries.getMessage();', /Expected 1 arguments/],
		['api.queries.getMessage({});', /'id' is missing/],
		['api.mutations.delete();', /Expected 1 arguments/],
		['api.queries.Me({ nope: 1 });', /not assignable/],
	])('rejects %s', async (call, message) => {
		const usage = `${USAGE}\nvoid ${call}`;
		expect(typeCheck({ 'generated.ts': await run(DOCUMENTS), 'usage.ts': usage }).join('\n')).toMatch(message);
	});

	it('imports only from @apollo/client', async () => {
		const modules = [...(await run(DOCUMENTS)).matchAll(/from '([^']+)'/g)].map((match) => match[1]);
		expect(new Set(modules)).toEqual(new Set(['@apollo/client']));
	});

	it('type checks without operations', async () => {
		const generated = await run('fragment Parts on Message { id }');
		expect(typeCheck({ 'generated.ts': generated })).toEqual([]);
	});

	it('uses the configured class name and error policy', () => {
		const { content } = generate('query Me { me }', { wrapperClassName: 'Api', errorPolicy: 'all' }) as { content: string };
		expect(content).toContain('export class Api {');
		expect(content).toContain("errorPolicy: 'all'");
	});

	it('skips anonymous operations', () => {
		const { content } = generate('{ me }') as { content: string };
		expect(content).toContain('readonly queries = {};');
	});
});

describe('rejected input', () => {
	it.each(['A {} ; process.exit(1) //', "A'", 'class', 'await', 'string', 'ApolloClient', '1A', ''])(
		'wrapperClassName %j',
		(wrapperClassName) => {
			expect(() => generate('query Me { me }', { wrapperClassName })).toThrow(/Invalid wrapperClassName/);
		},
	);

	it.each(["none' }); process.exit(1); ({ x: '", 'NONE', 1])('errorPolicy %j', (errorPolicy) => {
		expect(() => generate('query Me { me }', { errorPolicy })).toThrow(/Invalid errorPolicy/);
	});

	it.each([
		['query constructor { me }', /not allowed/],
		['query __proto__ { me }', /not allowed/],
		['query A { me } query A { me }', /Duplicate/],
		['query A { me } mutation A { postMessage(input: { text: "x" }) { id } }', /Duplicate/],
	])('%s', (source, message) => {
		expect(() => generate(source)).toThrow(message);
	});

	it('a class name equal to a document name', () => {
		expect(() => generate('query Me { me }', { wrapperClassName: 'MeDocument' })).toThrow(/collides/);
	});

	it.each([undefined, 'change-case-all#pascalCase', { typeNames: 'keep' }])('namingConvention %j', (namingConvention) => {
		expect(() => validate(schema, [], { namingConvention }, {} as never)).toThrow(/namingConvention: 'keep'/);
	});

	it('accepts namingConvention keep, and stops generation otherwise', async () => {
		expect(() => validate(schema, [], { namingConvention: 'keep' }, {} as never)).not.toThrow();
		await expect(run(DOCUMENTS, { namingConvention: undefined })).rejects.toThrow();
	});
});
