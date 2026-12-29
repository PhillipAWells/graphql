/** Relay page information, as `async-graphql` serialises it. */
export interface IPageInfo {
	hasNextPage: boolean;
	hasPreviousPage: boolean;
	startCursor?: string | null;
	endCursor?: string | null;
}

/** One Relay edge. The cursor is opaque: pass it back to the server unchanged. */
export interface IEdge<T> {
	node: T;
	cursor: string;
}

/** A Relay connection. */
export interface IConnection<T> {
	edges: ReadonlyArray<IEdge<T>>;
	pageInfo: IPageInfo;
}

/**
 * Returns the nodes of a connection in order.
 *
 * @returns The nodes, or an empty array for a missing connection.
 */
export function connectionNodes<T>(connection: IConnection<T> | null | undefined): T[] {
	return connection ? connection.edges.map((edge) => edge.node) : [];
}
