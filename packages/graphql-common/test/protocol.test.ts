import { CombinedGraphQLErrors, ServerError } from '@apollo/client/errors';
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { GraphQLClientError, GRAPHQL_ERROR_CODES, hasErrorCode, WS_CLOSE_CODES } from '../src/index.js';
import * as protocol from '../src/protocol.js';

const vectors = JSON.parse(readFileSync(new URL('../../../testdata/vectors/protocol.json', import.meta.url), 'utf8')) as Record<
	string,
	unknown
>;

describe('wire contract', () => {
	it('equals protocol.json', () => {
		expect({
			paths: protocol.GRAPHQL_PATHS,
			wsSubprotocol: protocol.WS_SUBPROTOCOL,
			connectionInitKey: protocol.CONNECTION_INIT_KEY,
			bearerScheme: protocol.BEARER_SCHEME,
			errorCodes: Object.values(GRAPHQL_ERROR_CODES),
			closeCodes: WS_CLOSE_CODES,
			timingMs: protocol.TIMING_MS,
			maxMessageBytes: protocol.MAX_MESSAGE_BYTES,
		}).toEqual(vectors);
	});
});

describe('hasErrorCode', () => {
	const errors = [{ message: 'no', extensions: { code: 'FORBIDDEN' } }];
	const serverError = (bodyText: string) => new ServerError('401', { response: new Response(null, { status: 401 }), bodyText });

	it('reads GraphQL errors', () => {
		const error = new CombinedGraphQLErrors({ errors });
		expect(hasErrorCode(error, 'FORBIDDEN')).toBe(true);
		expect(hasErrorCode(error, 'UNAUTHENTICATED')).toBe(false);
	});

	it('reads the body of a refused request', () => {
		expect(hasErrorCode(serverError(JSON.stringify({ errors })), 'FORBIDDEN')).toBe(true);
		expect(hasErrorCode(serverError('<html>'), 'FORBIDDEN')).toBe(false);
		expect(hasErrorCode(serverError('null'), 'FORBIDDEN')).toBe(false);
	});

	it('reads client errors and ignores anything else', () => {
		expect(hasErrorCode(new GraphQLClientError('DISPOSED', 'x'), 'DISPOSED')).toBe(true);
		expect(hasErrorCode(new Error('FORBIDDEN'), 'FORBIDDEN')).toBe(false);
		expect(hasErrorCode(undefined, 'FORBIDDEN')).toBe(false);
	});
});
