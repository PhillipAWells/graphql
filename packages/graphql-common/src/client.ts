import { ApolloClient, ApolloLink, InMemoryCache, type ErrorLike } from '@apollo/client';
import { CombinedGraphQLErrors, ServerError, ServerParseError } from '@apollo/client/errors';
import { SetContextLink } from '@apollo/client/link/context';
import { ErrorLink } from '@apollo/client/link/error';
import { HttpLink } from '@apollo/client/link/http';
import { RetryLink } from '@apollo/client/link/retry';
import { GraphQLWsLink } from '@apollo/client/link/subscriptions';
import { createClient, type Client } from 'graphql-ws';
import { Observable } from 'rxjs';

import { GraphQLClientError } from './errors.js';
import { BEARER_SCHEME, CONNECTION_INIT_KEY, TIMING_MS } from './protocol.js';
import { assertSecureUri } from './secure-uri.js';

/** State of the subscription socket. HTTP requests do not change it. */
export const GraphQLConnectionState = {
	/** No socket is wanted: nothing has subscribed, or the last subscription ended. */
	Idle: 'Idle',
	Connecting: 'Connecting',
	Connected: 'Connected',
	Reconnecting: 'Reconnecting',
	/** The client was disposed. */
	Disconnected: 'Disconnected',
	/** A subscription failed and is not being retried. */
	Error: 'Error',
} as const;

export type GraphQLConnectionState = (typeof GraphQLConnectionState)[keyof typeof GraphQLConnectionState];

export type TokenProvider = () => string | null | undefined | Promise<string | null | undefined>;

export interface IGraphQLClientOptions {
	/** `https`, or `http` to a loopback host. */
	httpUri: string;
	/** `wss`, or `ws` to a loopback host. Without it, subscriptions fail. */
	wsUri?: string;
	/** Called for every HTTP request and every socket connection. */
	getToken?: TokenProvider;
	cache?: ApolloClient.Options['cache'];
	defaultOptions?: ApolloClient.DefaultOptions;
	/** Receives every failed operation. The client itself logs nothing. */
	onError?: (error: ErrorLike) => void;
}

export interface IGraphQLClient {
	client: ApolloClient;
	getConnectionState: () => GraphQLConnectionState;
	/** Calls `listener` after each change. Returns the function that removes it. */
	subscribeConnectionState: (listener: (state: GraphQLConnectionState) => void) => () => void;
	/** Closes the socket and connects again at once, if a subscription is active. */
	restartConnection: () => void;
	/** Clears the cache and restarts the socket, for example on logout. */
	reset: () => Promise<void>;
	/** Ends every operation and leaves no timer or socket. */
	dispose: () => void;
}

const RETRY_ATTEMPTS = 3;
const SOCKET_RETRY_ATTEMPTS = 5;
const SOCKET_RETRY_MAX_MS = 30_000;

function isTransient(error: ErrorLike): boolean {
	if (ServerError.is(error) || ServerParseError.is(error)) {
		return error.statusCode === 429 || error.statusCode >= 500;
	}
	// `fetch` reports a network failure as a `TypeError`.
	return error.name === 'TypeError';
}

interface ISocket {
	client: Client;
	/** Ends a pending retry delay. Returns false if none was pending. */
	skipDelay: () => boolean;
}

/**
 * Creates an Apollo Client for one server: HTTP for queries and mutations,
 * `graphql-transport-ws` for subscriptions.
 *
 * @throws {GraphQLClientError} If a URI is invalid or would send the token in clear text.
 */
export function createGraphQLClient(options: IGraphQLClientOptions): IGraphQLClient {
	const { httpUri, wsUri, getToken } = options;
	assertSecureUri(httpUri, 'http');
	if (wsUri !== undefined) assertSecureUri(wsUri, 'ws');

	let state: GraphQLConnectionState = GraphQLConnectionState.Idle;
	let disposed = false;
	let subscriptions = 0;
	const listeners = new Set<(state: GraphQLConnectionState) => void>();
	const cancels = new Set<() => void>();

	const setState = (next: GraphQLConnectionState): void => {
		if (state === next) return;
		state = next;
		for (const listener of [...listeners]) listener(next);
	};

	// A failing provider is not a network failure, so it must not be retried.
	const token = async (): Promise<string | null | undefined> => {
		try {
			return await getToken?.();
		} catch (cause) {
			throw new GraphQLClientError('TOKEN_UNAVAILABLE', 'getToken failed', { cause });
		}
	};
	const authorization = async (): Promise<Record<string, string>> => {
		const value = await token();
		return value ? { [CONNECTION_INIT_KEY]: `${BEARER_SCHEME} ${value}` } : {};
	};

	const createSocket = (url: string): ISocket => {
		let wake: (() => void) | undefined;
		let skipNext = false;
		const client = createClient({
			url,
			connectionParams: authorization,
			keepAlive: TIMING_MS.clientPing,
			connectionAckWaitTimeout: TIMING_MS.initTimeout,
			retryAttempts: SOCKET_RETRY_ATTEMPTS,
			// Fatal close codes are refused before this is asked. Without it, a failed
			// connection attempt (an error event, not a close) would not be retried.
			// A `GraphQLClientError` comes from `connectionParams`: see `token`.
			shouldRetry: (error) => !disposed && !(error instanceof GraphQLClientError),
			retryWait: (retries) =>
				new Promise<void>((resolve) => {
					if (skipNext || disposed) {
						skipNext = false;
						resolve();
						return;
					}
					const delay = Math.min(1000 * 2 ** retries, SOCKET_RETRY_MAX_MS) * (0.5 + Math.random() / 2);
					const timer = setTimeout(() => wake?.(), delay);
					wake = () => {
						clearTimeout(timer);
						wake = undefined;
						resolve();
					};
				}),
			on: {
				connecting: (isRetry) => setState(isRetry ? GraphQLConnectionState.Reconnecting : GraphQLConnectionState.Connecting),
				connected: () => setState(GraphQLConnectionState.Connected),
				closed: () => {
					if (disposed) return;
					// The socket can close after the failure that ended the last subscription.
					if (subscriptions === 0 && state === GraphQLConnectionState.Error) return;
					setState(subscriptions > 0 ? GraphQLConnectionState.Reconnecting : GraphQLConnectionState.Idle);
				},
			},
		});
		return {
			client,
			skipDelay: () => {
				if (!wake) {
					skipNext = true;
					return false;
				}
				wake();
				return true;
			},
		};
	};

	const socket = wsUri === undefined ? undefined : createSocket(wsUri);

	// The outermost link: it knows every running operation, so `dispose` can end them.
	const trackLink = new ApolloLink(
		(operation, forward) =>
			new Observable<ApolloLink.Result>((observer) => {
				if (disposed) {
					observer.error(new GraphQLClientError('DISPOSED', 'The GraphQL client was disposed'));
					return;
				}
				const isSubscription = operation.operationType === 'subscription' && socket !== undefined;
				let finished = false;
				const finish = (): void => {
					if (finished) return;
					finished = true;
					cancels.delete(cancel);
					if (!isSubscription) return;
					subscriptions -= 1;
					if (subscriptions === 0 && !disposed && state !== GraphQLConnectionState.Error) setState(GraphQLConnectionState.Idle);
				};
				const cancel = (): void => {
					inner.unsubscribe();
					finish();
					if (isSubscription) observer.complete();
					else observer.error(new GraphQLClientError('DISPOSED', 'The GraphQL client was disposed'));
				};
				if (isSubscription) subscriptions += 1;
				cancels.add(cancel);
				const inner = forward(operation).subscribe({
					next: (result) => observer.next(result),
					error: (error: unknown) => {
						if (isSubscription && !CombinedGraphQLErrors.is(error)) setState(GraphQLConnectionState.Error);
						finish();
						observer.error(error);
					},
					complete: () => {
						finish();
						observer.complete();
					},
				});
				return () => {
					inner.unsubscribe();
					finish();
				};
			}),
	);

	const errorLink = new ErrorLink(({ error }) => {
		options.onError?.(error);
	});

	const httpLink = ApolloLink.from([
		new RetryLink({
			delay: { initial: 300, max: 5000, jitter: true },
			attempts: {
				max: RETRY_ATTEMPTS,
				retryIf: (error, operation) => operation.operationType === 'query' && isTransient(error),
			},
		}),
		new SetContextLink(async (previous) => ({
			headers: { ...(previous.headers as Record<string, string> | undefined), ...(await authorization()) },
		})),
		new HttpLink({ uri: httpUri, credentials: 'omit' }),
	]);

	const subscriptionLink = socket
		? new GraphQLWsLink(socket.client)
		: new ApolloLink(
				() =>
					new Observable<ApolloLink.Result>((observer) => {
						observer.error(new GraphQLClientError('SUBSCRIPTIONS_NOT_CONFIGURED', 'Set wsUri to use subscriptions'));
					}),
			);

	const client = new ApolloClient({
		cache: options.cache ?? new InMemoryCache(),
		defaultOptions: options.defaultOptions,
		link: ApolloLink.from([
			trackLink,
			errorLink,
			ApolloLink.split((operation) => operation.operationType === 'subscription', subscriptionLink, httpLink),
		]),
	});

	const restartConnection = (): void => {
		if (disposed || !socket) return;
		// Waiting to reconnect: do it now. Otherwise drop the current socket.
		if (subscriptions > 0 && socket.skipDelay()) return;
		if (subscriptions > 0) socket.client.terminate();
		else setState(GraphQLConnectionState.Idle);
	};

	return {
		client,
		getConnectionState: () => state,
		subscribeConnectionState: (listener) => {
			listeners.add(listener);
			return () => {
				listeners.delete(listener);
			};
		},
		restartConnection,
		reset: async () => {
			if (disposed) return;
			await client.clearStore();
			restartConnection();
		},
		dispose: () => {
			if (disposed) return;
			disposed = true;
			for (const cancel of [...cancels]) cancel();
			client.stop();
			if (socket) {
				// Order matters: `dispose` stops reconnecting, then the delay and socket go.
				// It rejects when a connection attempt is cut off, which is the intent.
				void Promise.resolve(socket.client.dispose()).catch(() => undefined);
				socket.skipDelay();
				socket.client.terminate();
			}
			setState(GraphQLConnectionState.Disconnected);
		},
	};
}
