import type { ApolloClient } from '@apollo/client';
import { generate } from '@graphql-codegen/cli';
import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';

import { createGraphQLClient, GraphQLConnectionState, hasErrorCode, WS_CLOSE_CODES, type IGraphQLClient } from '../src/index.js';
import { CONNECTION_INIT_KEY, WS_SUBPROTOCOL } from '../src/protocol.js';

// The static test tokens of the example server.
const USER = 'test-only-user-token';
const ADMIN = 'test-only-admin-token';
const EXPIRING = 'test-only-expiring-token';

const DOCUMENTS = `
query Me { me }
query Messages($first: Int) {
	messages(first: $first) { edges { cursor node { id text } } pageInfo { hasNextPage } }
}
query AuditLog { auditLog }
mutation Post($text: String!) { postMessage(text: $text) { id text } }
subscription Posted { messagePosted { id text } }
`;

interface IResult {
	data?: Record<string, unknown>;
	error?: unknown;
}

interface ISubscribable {
	subscribe: (observer: { next: (result: IResult) => void; error: (error: unknown) => void }) => { unsubscribe: () => void };
}

interface IWrapper {
	queries: {
		Me: () => Promise<IResult>;
		Messages: (variables?: { first?: number }) => Promise<IResult>;
		AuditLog: () => Promise<IResult>;
	};
	mutations: { Post: (variables: { text: string }) => Promise<IResult> };
	subscriptions: { Posted: () => ISubscribable };
}

const root = fileURLToPath(new URL('../../../', import.meta.url));
const generated = fileURLToPath(new URL('./.generated/', import.meta.url));

let server: ChildProcess | undefined;
let httpUri: string;
let wsUri: string;
let Wrapper: new (client: ApolloClient) => IWrapper;
const clients: IGraphQLClient[] = [];

/** Builds the server and returns the path of its program. */
function buildServer(): string {
	const output = execFileSync(
		'cargo',
		['build', '--locked', '-p', 'pawells-graphql-server', '--example', 'demo', '--message-format=json-render-diagnostics'],
		{ cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 64 * 1024 * 1024 },
	);
	for (const line of output.split('\n').filter(Boolean)) {
		const message = JSON.parse(line) as { reason: string; executable?: string | null; target?: { name: string } };
		if (message.reason === 'compiler-artifact' && message.target?.name === 'demo' && message.executable) return message.executable;
	}
	throw new Error('Cargo did not report the example program');
}

/** Starts the program itself, not `cargo run`, so that stopping it stops the server. */
function startServer(program: string): Promise<string> {
	const child = spawn(program, [], { stdio: ['ignore', 'pipe', 'inherit'] });
	server = child;
	return new Promise((resolve, reject) => {
		child.once('error', reject);
		child.once('exit', (code) => reject(new Error(`The server exited with code ${code}`)));
		createInterface({ input: child.stdout! }).once('line', resolve);
	});
}

async function generateWrapper(): Promise<void> {
	const [output] = (await generate(
		{
			schema: readFileSync(new URL('../../../testdata/schema.graphql', import.meta.url), 'utf8'),
			documents: DOCUMENTS,
			silent: true,
			generates: {
				'generated.ts': { plugins: ['@graphql-codegen/typescript-operations', '@graphql-codegen/typed-document-node', 'wrapper'] },
			},
			config: { namingConvention: 'keep', useTypeImports: true, documentNodeImport: '@apollo/client#TypedDocumentNode' },
			pluginLoader: (name) => import(name === 'wrapper' ? '@pawells/graphql-codegen-ts' : name),
		},
		false,
	)) as { content: string }[];
	mkdirSync(generated, { recursive: true });
	writeFileSync(`${generated}client.ts`, output!.content);
	const path = './.generated/client.ts';
	({ ApolloWrapper: Wrapper } = (await import(/* @vite-ignore */ path)) as { ApolloWrapper: typeof Wrapper });
}

function connect(getToken: () => string): { graphql: IGraphQLClient; api: IWrapper } {
	const graphql = createGraphQLClient({ httpUri, wsUri, getToken });
	clients.push(graphql);
	return { graphql, api: new Wrapper(graphql.client) };
}

function watch(api: IWrapper): { texts: string[]; errors: unknown[]; stop: () => void } {
	const texts: string[] = [];
	const errors: unknown[] = [];
	const subscription = api.subscriptions.Posted().subscribe({
		next: ({ data, error }) => {
			if (error) errors.push(error);
			else texts.push((data!.messagePosted as { text: string }).text);
		},
		error: (error) => errors.push(error),
	});
	return { texts, errors, stop: () => subscription.unsubscribe() };
}

/** Posts until the subscription has seen the text: nothing tells when the server has registered it. */
async function postUntilSeen(api: IWrapper, texts: string[], text: string): Promise<void> {
	await vi.waitFor(
		async () => {
			await api.mutations.Post({ text });
			expect(texts).toContain(text);
		},
		{ timeout: 10_000, interval: 50 },
	);
}

beforeAll(async () => {
	const program = buildServer();
	await generateWrapper();
	httpUri = await startServer(program);
	wsUri = `${httpUri.replace(/^http/, 'ws')}/ws`;
});

afterEach(() => {
	for (const client of clients.splice(0)) client.dispose();
});

afterAll(() => {
	server?.kill();
	rmSync(generated, { recursive: true, force: true });
});

describe('the client against the example server', () => {
	it('runs an authenticated mutation, query and subscription', async () => {
		const { api } = connect(() => USER);
		expect((await api.queries.Me()).data).toEqual({ me: 'user' });

		const posted = watch(api);
		await postUntilSeen(api, posted.texts, 'hello');
		posted.stop();
		expect(posted.errors).toEqual([]);

		const { data } = await api.queries.Messages({ first: 1 });
		const connection = data!.messages as { edges: { node: { text: string } }[] };
		expect(connection.edges.map((edge) => edge.node.text)).toEqual(['hello']);
	});

	it('refuses a wrong token on both transports', async () => {
		const { api } = connect(() => 'wrong');
		await expect(api.queries.Me()).rejects.toSatisfy((error) => hasErrorCode(error, 'UNAUTHENTICATED'));

		const posted = watch(api);
		await vi.waitFor(() => expect(posted.errors).toHaveLength(1), { timeout: 10_000 });
		expect(posted.texts).toEqual([]);
	});

	it('refuses a missing role', async () => {
		await expect(connect(() => USER).api.queries.AuditLog()).rejects.toSatisfy((error) => hasErrorCode(error, 'FORBIDDEN'));
		expect((await connect(() => ADMIN).api.queries.AuditLog()).data).toEqual({ auditLog: ['server started'] });
	});

	it('closes an expired connection with its own code', async () => {
		const socket = new WebSocket(wsUri, WS_SUBPROTOCOL);
		socket.onopen = () =>
			socket.send(JSON.stringify({ type: 'connection_init', payload: { [CONNECTION_INIT_KEY]: `Bearer ${EXPIRING}` } }));
		const code = await new Promise<number>((resolve) => {
			socket.onclose = (event) => resolve(event.code);
		});
		expect(code).toBe(WS_CLOSE_CODES.tokenExpired);
	});

	it('reconnects with a fresh token after expiry', async () => {
		let socketToken = EXPIRING;
		const { graphql, api } = connect(() => socketToken);
		const states: GraphQLConnectionState[] = [];
		graphql.subscribeConnectionState((state) => {
			states.push(state);
			// The next connection must get a token that lasts.
			if (state === GraphQLConnectionState.Connected) socketToken = USER;
		});

		const posted = watch(api);
		await vi.waitFor(() => expect(states.filter((state) => state === GraphQLConnectionState.Connected)).toHaveLength(2), {
			timeout: 20_000,
		});
		expect(states).toContain(GraphQLConnectionState.Reconnecting);
		await postUntilSeen(api, posted.texts, 'again');
		posted.stop();
	});
});
