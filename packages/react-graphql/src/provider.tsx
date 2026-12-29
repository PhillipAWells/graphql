import { ApolloProvider } from '@apollo/client/react';
import { createGraphQLClient, type IGraphQLClient, type IGraphQLClientOptions } from '@pawells/graphql-common';
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';

import { GraphQLContext } from './context.js';

export interface IGraphQLProviderProps {
	/**
	 * A new `httpUri`, `wsUri` or `cache` replaces the client. `getToken` and `onError`
	 * are always the newest ones. `defaultOptions` is read when a client is created.
	 */
	options: IGraphQLClientOptions;
	/** Identifies the signed-in user. A change replaces the client and clears the cache. */
	sessionKey?: string | number | null;
	/** Shown while there is no client. */
	fallback?: ReactNode;
	children?: ReactNode;
}

interface IEntry {
	deps: readonly unknown[];
	value: IGraphQLClient;
}

// The `sessionKey` each passed cache was last used with. It outlives the providers.
const cacheSessions = new WeakMap<NonNullable<IGraphQLClientOptions['cache']>, IGraphQLProviderProps['sessionKey']>();

/** Creates the client, provides it to Apollo's hooks and disposes it on unmount. */
export function GraphQLProvider({ options, sessionKey, fallback = null, children }: IGraphQLProviderProps): ReactNode {
	const { httpUri, wsUri, cache } = options;
	const [entry, setEntry] = useState<IEntry | null>(null);
	const latest = useRef(options);
	useLayoutEffect(() => {
		latest.current = options;
	});

	useEffect(() => {
		// A cache passed in outlives the client, and with it the last user's data.
		if (cache) {
			if (cacheSessions.has(cache) && cacheSessions.get(cache) !== sessionKey) void cache.reset();
			cacheSessions.set(cache, sessionKey);
		}
		const value = createGraphQLClient({
			httpUri,
			wsUri,
			cache,
			defaultOptions: latest.current.defaultOptions,
			getToken: () => latest.current.getToken?.(),
			onError: (error) => latest.current.onError?.(error),
		});
		setEntry({ deps: [httpUri, wsUri, cache, sessionKey], value });
		return () => value.dispose();
	}, [httpUri, wsUri, cache, sessionKey]);

	// Until the effect has run for new inputs, the old client must not be used.
	const current = entry && [httpUri, wsUri, cache, sessionKey].every((dep, index) => Object.is(dep, entry.deps[index]));
	if (!current) return fallback;

	return (
		<GraphQLContext.Provider value={entry.value}>
			<ApolloProvider client={entry.value.client}>{children}</ApolloProvider>
		</GraphQLContext.Provider>
	);
}
