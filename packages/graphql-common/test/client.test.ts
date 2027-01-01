import { gql } from '@apollo/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { createGraphQLClient, GraphQLClientError, GraphQLConnectionState, hasErrorCode, type IGraphQLClient } from '../src/index.js';
import { FakeSocket } from './fake-socket.js';

const QUERY = gql`
	query Me {
		me
	}
`;
const MUTATION = gql`
	mutation Post {
		post
	}
`;
const SUBSCRIPTION = gql`
	subscription Posted {
		posted
	}
`;

const json = (body: unknown, status = 200) =>
	new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

let fetchMock: ReturnType<typeof vi.fn<typeof fetch>>;
let created: IGraphQLClient[] = [];

function create(options: Partial<Parameters<typeof createGraphQLClient>[0]> = {}): IGraphQLClient {
	const result = createGraphQLClient({ httpUri: 'https://api.example.com/graphql', ...options });
	created.push(result);
	return result;
}

const withSocket = (options: Partial<Parameters<typeof createGraphQLClient>[0]> = {}) =>
	create({ wsUri: 'wss://api.example.com/graphql/ws', ...options });

function subscribe(client: IGraphQLClient) {
	const events = { next: [] as unknown[], error: undefined as unknown, complete: false };
	const subscription = client.client.subscribe({ query: SUBSCRIPTION }).subscribe({
		next: (result) => {
			if (result.error) events.error = result.error;
			else events.next.push(result.data);
		},
		error: (error: unknown) => {
			events.error = error;
		},
		complete: () => {
			events.complete = true;
		},
	});
	return { events, subscription };
}

beforeEach(() => {
	vi.useFakeTimers();
	FakeSocket.instances = [];
	FakeSocket.closesLater = false;
	fetchMock = vi.fn<typeof fetch>(async () => json({ data: { me: 'ada', post: 'ok' } }));
	vi.stubGlobal('fetch', fetchMock);
	vi.stubGlobal('WebSocket', FakeSocket);
});

afterEach(() => {
	for (const client of created) client.dispose();
	created = [];
	vi.useRealTimers();
	vi.unstubAllGlobals();
	vi.restoreAllMocks();
});

const headersOf = (call: number) => fetchMock.mock.calls[call]![1]!.headers as Record<string, string>;

describe('HTTP', () => {
	it('reads the token for every request and omits credentials', async () => {
		let count = 0;
		const { client } = create({ getToken: async () => `t${++count}` });
		await client.query({ query: QUERY, fetchPolicy: 'network-only' });
		await client.query({ query: QUERY, fetchPolicy: 'network-only' });
		expect([headersOf(0).authorization, headersOf(1).authorization]).toEqual(['Bearer t1', 'Bearer t2']);
		expect(fetchMock.mock.calls[0]![1]!.credentials).toBe('omit');
	});

	it('sends no authorization header without a token', async () => {
		await create().client.query({ query: QUERY });
		expect(headersOf(0)).not.toHaveProperty('authorization');
	});

	it.each([
		['a network error', () => Promise.reject(new TypeError('fetch failed'))],
		['429', () => Promise.resolve(json({}, 429))],
		['503', () => Promise.resolve(json({}, 503))],
	])('retries a query after %s', async (_name, failure) => {
		fetchMock.mockImplementationOnce(failure);
		const promise = create().client.query({ query: QUERY });
		await vi.runAllTimersAsync();
		await expect(promise).resolves.toMatchObject({ data: { me: 'ada' } });
		expect(fetchMock).toHaveBeenCalledTimes(2);
	});

	it('never retries a mutation', async () => {
		fetchMock.mockImplementation(() => Promise.reject(new TypeError('fetch failed')));
		const promise = expect(create().client.mutate({ mutation: MUTATION })).rejects.toThrow('fetch failed');
		await vi.runAllTimersAsync();
		await promise;
		expect(fetchMock).toHaveBeenCalledTimes(1);
	});

	it('does not retry a refused request, and reports it to onError only', async () => {
		const spies = (['log', 'warn', 'error', 'info', 'debug'] as const).map((name) => vi.spyOn(console, name));
		fetchMock.mockImplementation(async () => json({ errors: [{ message: 'no', extensions: { code: 'UNAUTHENTICATED' } }] }, 401));
		const onError = vi.fn();
		const promise = expect(create({ onError }).client.query({ query: QUERY })).rejects.toSatisfy((error) =>
			hasErrorCode(error, 'UNAUTHENTICATED'),
		);
		await vi.runAllTimersAsync();
		await promise;
		expect(fetchMock).toHaveBeenCalledTimes(1);
		expect(onError).toHaveBeenCalledTimes(1);
		for (const spy of spies) expect(spy).not.toHaveBeenCalled();
	});

	it('does not retry when getToken fails', async () => {
		const getToken = vi.fn(() => {
			throw new TypeError('no session');
		});
		const promise = expect(create({ getToken }).client.query({ query: QUERY })).rejects.toMatchObject({ code: 'TOKEN_UNAVAILABLE' });
		await vi.runAllTimersAsync();
		await promise;
		expect(getToken).toHaveBeenCalledTimes(1);
		expect(fetchMock).not.toHaveBeenCalled();
	});

	it.each([[{ httpUri: 'http://api.example.com/graphql' }], [{ wsUri: 'ws://api.example.com/graphql/ws' }]])(
		'rejects insecure URIs %o',
		(options) => {
			expect(() => create(options)).toThrow(GraphQLClientError);
		},
	);

	it('fails a subscription clearly without wsUri', async () => {
		const { events } = subscribe(create());
		await vi.advanceTimersByTimeAsync(0);
		expect(events.error).toMatchObject({ code: 'SUBSCRIPTIONS_NOT_CONFIGURED' });
		expect(FakeSocket.instances).toHaveLength(0);
	});
});

describe('subscriptions', () => {
	it('starts Idle, connects on subscribe and returns to Idle', async () => {
		const client = withSocket({ getToken: () => 'a' });
		const states: string[] = [];
		client.subscribeConnectionState((state) => states.push(state));
		expect(client.getConnectionState()).toBe(GraphQLConnectionState.Idle);
		await vi.advanceTimersByTimeAsync(0);
		expect(FakeSocket.instances).toHaveLength(0);

		const { events, subscription } = subscribe(client);
		const socket = await FakeSocket.accept();
		expect(socket.protocol).toBe('graphql-transport-ws');
		expect(socket.sent[0]).toEqual({ type: 'connection_init', payload: { authorization: 'Bearer a' } });
		socket.receive({ type: 'next', id: socket.subscribeId(), payload: { data: { posted: 'hi' } } });
		await vi.advanceTimersByTimeAsync(0);
		expect(events.next).toEqual([{ posted: 'hi' }]);

		subscription.unsubscribe();
		await vi.advanceTimersByTimeAsync(0);
		expect(states).toEqual(['Connecting', 'Connected', 'Idle']);
	});

	it('reconnects with a fresh token after close 4402', async () => {
		let count = 0;
		const client = withSocket({ getToken: () => `t${++count}` });
		const { events } = subscribe(client);
		const first = await FakeSocket.accept();
		first.serverClose(4402);
		expect(client.getConnectionState()).toBe('Reconnecting');
		await vi.advanceTimersByTimeAsync(5000);
		const second = await FakeSocket.accept();
		expect(second).not.toBe(first);
		expect(second.sent[0]).toEqual({ type: 'connection_init', payload: { authorization: 'Bearer t2' } });
		expect(client.getConnectionState()).toBe('Connected');
		expect(events.error).toBeUndefined();
	});

	it('does not retry after close 1002', async () => {
		const client = withSocket();
		const { events } = subscribe(client);
		await vi.advanceTimersByTimeAsync(0);
		FakeSocket.instances[0]!.open();
		await vi.advanceTimersByTimeAsync(0);
		FakeSocket.instances[0]!.serverClose(1002);
		await vi.advanceTimersByTimeAsync(120_000);
		expect(FakeSocket.instances).toHaveLength(1);
		expect(events.error).toBeDefined();
		expect(client.getConnectionState()).toBe('Error');
	});

	it('does not retry when getToken fails', async () => {
		const getToken = vi.fn(() => {
			throw new TypeError('no session');
		});
		const { events } = subscribe(withSocket({ getToken }));
		await vi.advanceTimersByTimeAsync(0);
		FakeSocket.instances[0]!.open();
		await vi.advanceTimersByTimeAsync(120_000);
		expect(events.error).toMatchObject({ code: 'TOKEN_UNAVAILABLE' });
		expect(getToken).toHaveBeenCalledTimes(1);
		expect(FakeSocket.instances).toHaveLength(1);
	});

	it('stays in the Error state when the socket closes after the failure', async () => {
		FakeSocket.closesLater = true;
		const client = withSocket({ getToken: () => Promise.reject(new TypeError('no session')) });
		const states: GraphQLConnectionState[] = [];
		client.subscribeConnectionState((state) => states.push(state));
		const { events } = subscribe(client);
		await vi.advanceTimersByTimeAsync(0);
		FakeSocket.instances[0]!.open();
		await vi.advanceTimersByTimeAsync(1000);
		expect(events.error).toMatchObject({ code: 'TOKEN_UNAVAILABLE' });
		expect(FakeSocket.instances[0]!.readyState).toBe(FakeSocket.CLOSED);
		expect(states).toEqual(['Connecting', 'Error']);
	});

	it('retries a connection that fails to open', async () => {
		subscribe(withSocket());
		await vi.advanceTimersByTimeAsync(0);
		FakeSocket.instances[0]!.fail();
		await vi.advanceTimersByTimeAsync(5000);
		expect(FakeSocket.instances).toHaveLength(2);
	});

	it('restartConnection and reset open a new socket', async () => {
		const client = withSocket();
		subscribe(client);
		await FakeSocket.accept();
		client.restartConnection();
		await vi.advanceTimersByTimeAsync(0);
		await FakeSocket.accept();
		const clearStore = vi.spyOn(client.client, 'clearStore');
		await client.reset();
		await vi.advanceTimersByTimeAsync(0);
		await FakeSocket.accept();
		expect(clearStore).toHaveBeenCalledOnce();
		expect(FakeSocket.instances).toHaveLength(3);
		expect(FakeSocket.open()).toHaveLength(1);
	});

	it('restartConnection skips a pending retry delay', async () => {
		const client = withSocket();
		subscribe(client);
		(await FakeSocket.accept()).serverClose(4402);
		await vi.advanceTimersByTimeAsync(0);
		client.restartConnection();
		await vi.advanceTimersByTimeAsync(0);
		expect(FakeSocket.instances).toHaveLength(2);
	});

	it.each([
		['while connecting', async () => undefined],
		['while connected', async () => void (await FakeSocket.accept())],
		['while waiting to reconnect', async () => (await FakeSocket.accept()).serverClose(4402)],
	])('dispose %s leaves no timer or socket', async (_name, arrange) => {
		const client = withSocket();
		const { events } = subscribe(client);
		await vi.advanceTimersByTimeAsync(0);
		await arrange();
		await vi.advanceTimersByTimeAsync(0);
		client.dispose();
		await vi.advanceTimersByTimeAsync(0);
		expect(vi.getTimerCount()).toBe(0);
		expect(FakeSocket.open()).toHaveLength(0);
		expect(events.complete).toBe(true);
		expect(client.getConnectionState()).toBe('Disconnected');
		const count = FakeSocket.instances.length;
		await vi.advanceTimersByTimeAsync(120_000);
		expect(FakeSocket.instances).toHaveLength(count);
	});

	it('dispose ends a query that is waiting to retry', async () => {
		fetchMock.mockImplementation(() => Promise.reject(new TypeError('fetch failed')));
		const client = create();
		const promise = expect(client.client.query({ query: QUERY })).rejects.toBeDefined();
		await vi.advanceTimersByTimeAsync(0);
		client.dispose();
		await promise;
		expect(vi.getTimerCount()).toBe(0);
		await vi.runAllTimersAsync();
		expect(fetchMock).toHaveBeenCalledTimes(1);
	});
});
