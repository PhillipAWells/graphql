import { describe, expect, expectTypeOf, it } from 'vitest';

import { connectionNodes, type IConnection } from '../src/index.js';

describe('connectionNodes', () => {
	it('returns the nodes in edge order', () => {
		const connection: IConnection<number> = {
			edges: [
				{ node: 2, cursor: 'a' },
				{ node: 1, cursor: 'b' },
			],
			pageInfo: { hasNextPage: false, hasPreviousPage: false },
		};
		expect(connectionNodes(connection)).toEqual([2, 1]);
		expectTypeOf(connectionNodes(connection)).toEqualTypeOf<number[]>();
	});

	it('returns an empty array for a missing connection', () => {
		expect(connectionNodes(null)).toEqual([]);
		expect(connectionNodes(undefined)).toEqual([]);
	});
});
