// @vitest-environment jsdom
import { gql, InMemoryCache } from '@apollo/client';
import { useApolloClient, useSubscription } from '@apollo/client/react';
import { GraphQLClientError } from '@pawells/graphql-common';
import { act, cleanup, render, renderHook, screen } from '@testing-library/react';
import { StrictMode, type ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
	GraphQLConnectionState,
	GraphQLProvider,
	useConnectionState,
	useGraphQLReconnect,
	useGraphQLReset,
	type IGraphQLProviderProps,
} from '../src/index.js';

const SUBSCRIPTION = gql`
	subscription Posted {
		posted
	}
`;
const QUERY = gql`
	query Me {
		me
	}
`;

class FakeSocket {
	static readonly CONNECTING = 0;
	static readonly OPEN = 1;
	static readonly CLOSING = 2;
	static readonly CLOSED = 3;
	static instances: FakeSocket[] = [];
	static open = () => FakeSocket.instances.filter((socket) => socket.readyState < FakeSocket.CLOSING);

	readyState = 0;
	sent: string[] = [];
	onopen: (() => void) | null = null;
	onmessage: ((event: { data: string }) => void) | null = null;
	onclose: ((event: unknown) => void) | null = null;
	onerror: unknown = null;

	constructor() {
		FakeSocket.instances.push(this);
	}

	accept(): void {
		this.readyState = FakeSocket.OPEN;
		this.onopen?.();
		queueMicrotask(() => this.onmessage?.({ data: '{"type":"connection_ack"}' }));
	}

	send(data: string): void {
		this.sent.push(data);
	}

	close(code: number): void {
		if (this.readyState >= FakeSocket.CLOSING) return;
		this.readyState = FakeSocket.CLOSED;
		this.onclose?.({ code, reason: '' });
	}
}

const OPTIONS = { httpUri: 'https://api.example.com/graphql', wsUri: 'wss://api.example.com/graphql/ws' };
const flush = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));

let fetchMock: ReturnType<typeof vi.fn<typeof fetch>>;

beforeEach(() => {
	FakeSocket.instances = [];
	fetchMock = vi.fn<typeof fetch>(
		async () => new Response(JSON.stringify({ data: { me: 'ada' } }), { headers: { 'content-type': 'application/json' } }),
	);
	vi.stubGlobal('fetch', fetchMock);
	vi.stubGlobal('WebSocket', FakeSocket);
});

afterEach(() => {
	cleanup();
	vi.unstubAllGlobals();
});

let clients: unknown[] = [];

function Probe(): ReactNode {
	const client = useApolloClient();
	clients.push(client);
	useSubscription(SUBSCRIPTION);
	return <p>{useConnectionState()}</p>;
}

const tree = (props: Partial<IGraphQLProviderProps> = {}, options: Partial<IGraphQLProviderProps['options']> = {}) => (
	<GraphQLProvider {...props} options={{ ...OPTIONS, ...options }}>
		<Probe />
	</GraphQLProvider>
);

const distinct = () => new Set(clients).size;

describe('GraphQLProvider', () => {
	beforeEach(() => {
		clients = [];
	});

	it('shows the connection state', async () => {
		render(tree());
		await flush();
		expect(screen.getByText(GraphQLConnectionState.Connecting)).toBeTruthy();
		await act(async () => FakeSocket.instances[0]!.accept());
		await flush();
		expect(screen.getByText(GraphQLConnectionState.Connected)).toBeTruthy();
	});

	it('leaves no socket or live client after unmount in StrictMode', async () => {
		const view = render(<StrictMode>{tree()}</StrictMode>);
		await flush();
		await act(async () => FakeSocket.open().forEach((socket) => socket.accept()));
		await flush();
		expect(FakeSocket.open()).toHaveLength(1);
		const client = clients.at(-1) as ReturnType<typeof useApolloClient>;
		view.unmount();
		await flush();
		expect(FakeSocket.open()).toHaveLength(0);
		await expect(client.query({ query: QUERY })).rejects.toMatchObject({ code: 'DISPOSED' });
	});

	it.each([
		['httpUri', {}, { httpUri: 'https://other.example.com/graphql' }],
		['wsUri', {}, { wsUri: 'wss://other.example.com/graphql/ws' }],
		['cache', {}, { cache: new InMemoryCache() }],
		['sessionKey', { sessionKey: 'b' }, {}],
	])('replaces the client when %s changes', async (_name, props, options) => {
		const view = render(tree({ sessionKey: 'a' }));
		await flush();
		view.rerender(tree({ sessionKey: 'a', ...props }, options));
		await flush();
		expect(distinct()).toBe(2);
		expect(FakeSocket.open()).toHaveLength(1);
	});

	it('clears a passed cache when sessionKey changes, and only then', async () => {
		const cache = new InMemoryCache();
		const reset = vi.spyOn(cache, 'reset');
		const view = render(<StrictMode>{tree({ sessionKey: 'a' }, { cache })}</StrictMode>);
		await flush();
		expect(reset).not.toHaveBeenCalled();
		view.rerender(<StrictMode>{tree({ sessionKey: 'b' }, { cache })}</StrictMode>);
		await flush();
		expect(reset).toHaveBeenCalledOnce();
	});

	it.each([
		['another sessionKey', 'b', null],
		['the same sessionKey', 'a', { me: 'ada' }],
	])('after a remount with %s, a passed cache holds the right data', async (_name, sessionKey, expected) => {
		const cache = new InMemoryCache();
		const view = render(tree({ sessionKey: 'a' }, { cache }));
		await flush();
		cache.writeQuery({ query: QUERY, data: { me: 'ada' } });
		view.unmount();
		render(tree({ sessionKey }, { cache }));
		await flush();
		expect(cache.readQuery({ query: QUERY })).toEqual(expected);
	});

	it('keeps what a passed cache holds before its first provider', async () => {
		const cache = new InMemoryCache();
		cache.writeQuery({ query: QUERY, data: { me: 'ada' } });
		render(tree({ sessionKey: 'a' }, { cache }));
		await flush();
		expect(cache.readQuery({ query: QUERY })).toEqual({ me: 'ada' });
	});

	it('keeps the client for a new getToken and uses the newest', async () => {
		const view = render(tree({}, { getToken: () => 'old' }));
		await flush();
		view.rerender(tree({}, { getToken: () => 'new' }));
		await flush();
		expect(distinct()).toBe(1);
		await act(() => (clients[0] as ReturnType<typeof useApolloClient>).query({ query: QUERY }));
		expect(fetchMock.mock.calls[0]![1]!.headers).toMatchObject({ authorization: 'Bearer new' });
	});

	it('renders the fallback before there is a client', () => {
		const states: string[] = [];
		const Fallback = () => {
			states.push('fallback');
			return null;
		};
		render(tree({ fallback: <Fallback /> }));
		expect(states).toEqual(['fallback']);
	});

	const wrapper = ({ children }: { children: ReactNode }) => <GraphQLProvider options={OPTIONS}>{children}</GraphQLProvider>;

	it('useGraphQLReset clears the cache and useGraphQLReconnect is available', async () => {
		const { result } = renderHook(() => ({ client: useApolloClient(), reset: useGraphQLReset(), reconnect: useGraphQLReconnect() }), {
			wrapper,
		});
		await flush();
		result.current.client.writeQuery({ query: QUERY, data: { me: 'ada' } });
		act(() => result.current.reconnect());
		await act(() => result.current.reset());
		expect(result.current.client.readQuery({ query: QUERY })).toBeNull();
	});

	it.each([
		['useConnectionState', useConnectionState],
		['useGraphQLReconnect', useGraphQLReconnect],
		['useGraphQLReset', useGraphQLReset],
	])('%s throws outside the provider', (_name, hook) => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		expect(() => renderHook(() => hook())).toThrow(GraphQLClientError);
		vi.restoreAllMocks();
	});
});
