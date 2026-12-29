// The wire contract with the server. `testdata/vectors/protocol.json` holds the
// same values, and a test compares them.

export const GRAPHQL_PATHS = { http: '/graphql', ws: '/graphql/ws' } as const;

export const WS_SUBPROTOCOL = 'graphql-transport-ws';

export const CONNECTION_INIT_KEY = 'authorization';

export const BEARER_SCHEME = 'Bearer';

/** WebSocket close codes the server sends. */
export const WS_CLOSE_CODES = {
	rejected: 1002,
	notInitialised: 1011,
	idleTimeout: 3008,
	tokenExpired: 4402,
	initTimeout: 4408,
	duplicateId: 4409,
	tooManyInitRequests: 4429,
} as const;

export const TIMING_MS = { initTimeout: 10_000, clientPing: 15_000, serverIdleTimeout: 60_000 } as const;

export const MAX_MESSAGE_BYTES = 131_072;
