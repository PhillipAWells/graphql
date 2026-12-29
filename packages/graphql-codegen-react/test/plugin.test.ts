import { buildSchema, parse } from 'graphql';
import { describe, expect, it } from 'vitest';

import { plugin, validate } from '../src/index.js';
import { DOCUMENTS, run, SCHEMA, typeCheck } from './helpers.js';

const schema = buildSchema(SCHEMA);
const generate = (source: string) => plugin(schema, [{ document: parse(source) }], {});

const USAGE = `
import {
	usedeleteMutation,
	usegetMessageQuery,
	useMeQuery,
	useMessagesQuery,
	usePostedSubscription,
} from './generated.js';

export function Component(): string | undefined {
	const me = useMeQuery();
	useMeQuery({ fetchPolicy: 'network-only' });
	useMessagesQuery();
	useMessagesQuery({ variables: { first: 1 } });
	const found = usegetMessageQuery({ variables: { id: '1' } });
	const [post, state] = usedeleteMutation();
	void post({ variables: { input: { text: 'x' } } });
	const posted = usePostedSubscription({ variables: { color: 'RED' } });
	usePostedSubscription();
	const text: string | undefined = found.data?.message?.text;
	const id: string | undefined = state.data?.postMessage.id;
	const live: string | undefined = posted.data?.messagePosted.text;
	return text ?? id ?? live ?? me.data?.me;
}
`;

describe('generated hooks', () => {
	it('match the snapshot', () => {
		expect(generate(DOCUMENTS)).toMatchSnapshot();
	});

	it('type check in strict mode against @apollo/client', async () => {
		expect(typeCheck({ 'generated.ts': await run(DOCUMENTS), 'usage.ts': USAGE })).toEqual([]);
	});

	it.each([
		'usegetMessageQuery();',
		'usegetMessageQuery({ variables: {} });',
		'usedeleteMutation()[0]();',
		'usedeleteMutation()[0]({ variables: {} });',
		'useMeQuery({ variables: { nope: 1 } });',
	])('reject %s', async (call) => {
		const usage = `${USAGE}\n${call}`;
		expect(typeCheck({ 'generated.ts': await run(DOCUMENTS), 'usage.ts': usage })).not.toEqual([]);
	});

	it('import only from @apollo/client', async () => {
		const modules = [...(await run(DOCUMENTS)).matchAll(/from '([^']+)'/g)].map((match) => match[1]);
		expect(new Set(modules)).toEqual(new Set(['@apollo/client', '@apollo/client/react']));
	});

	it('import only the hooks they use', () => {
		const output = generate('query Me { me }') as { prepend: string[] };
		expect(output.prepend).toEqual(["import { useQuery } from '@apollo/client/react';"]);
	});

	it('are absent without named operations', () => {
		expect(generate('{ me }')).toEqual({ content: '' });
	});
});

describe('rejected input', () => {
	it.each(['query A { me } query A { me }', 'query A { me } mutation A { postMessage(input: { text: "x" }) { id } }'])('%s', (source) => {
		expect(() => generate(source)).toThrow(/Duplicate/);
	});

	it.each([undefined, 'change-case-all#pascalCase'])('namingConvention %j', (namingConvention) => {
		expect(() => validate(schema, [], { namingConvention }, {} as never)).toThrow(/namingConvention: 'keep'/);
	});

	it('accepts namingConvention keep', () => {
		expect(() => validate(schema, [], { namingConvention: 'keep' }, {} as never)).not.toThrow();
	});
});
