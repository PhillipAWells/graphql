import type { GraphQLConnectionState } from '@pawells/graphql-common';
import { useSyncExternalStore } from 'react';

import { useGraphQL } from './context.js';

/** The state of the subscription socket. Re-renders on change. */
export function useConnectionState(): GraphQLConnectionState {
	const { subscribeConnectionState, getConnectionState } = useGraphQL();
	return useSyncExternalStore(subscribeConnectionState, getConnectionState, getConnectionState);
}

/** A function that reconnects the subscription socket at once. */
export function useGraphQLReconnect(): () => void {
	return useGraphQL().restartConnection;
}

/** A function that clears the cache and reconnects, for example on logout. */
export function useGraphQLReset(): () => Promise<void> {
	return useGraphQL().reset;
}
