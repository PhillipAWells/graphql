import { describe, expect, it } from 'vitest';

import { GraphQLClientError } from '../src/index.js';
import { assertSecureUri } from '../src/secure-uri.js';

describe('assertSecureUri', () => {
	it.each([
		['https://api.example.com/graphql', 'http'],
		['wss://api.example.com/graphql/ws', 'ws'],
		['http://localhost:4000/graphql', 'http'],
		['http://127.0.0.1/graphql', 'http'],
		['http://127.200.3.4/graphql', 'http'],
		['ws://[::1]:4000/graphql/ws', 'ws'],
	] as const)('accepts %s', (uri, kind) => {
		expect(() => assertSecureUri(uri, kind)).not.toThrow();
	});

	it.each([
		['http://api.example.com/graphql', 'http'],
		['ws://api.example.com/graphql/ws', 'ws'],
		['http://localhost.example.com/graphql', 'http'],
		['http://127.0.0.1.example.com/graphql', 'http'],
		['https://user:secret@api.example.com/graphql', 'http'],
		['http://user@localhost/graphql', 'http'],
		['wss://api.example.com/graphql', 'http'],
		['https://api.example.com/graphql', 'ws'],
		['/graphql', 'http'],
	] as const)('rejects %s', (uri, kind) => {
		expect(() => assertSecureUri(uri, kind)).toThrow(GraphQLClientError);
	});

	it('does not repeat the URI in the message', () => {
		expect(() => assertSecureUri('https://user:secret@api.example.com', 'http')).toThrow(/^httpUri must not contain user info$/);
	});
});
