import { CombinedGraphQLErrors, ServerError } from '@apollo/client/errors';

/** The values the server puts in `extensions.code`. */
export const GRAPHQL_ERROR_CODES = {
	UNAUTHENTICATED: 'UNAUTHENTICATED',
	FORBIDDEN: 'FORBIDDEN',
	BAD_USER_INPUT: 'BAD_USER_INPUT',
	TOO_MANY_SUBSCRIPTIONS: 'TOO_MANY_SUBSCRIPTIONS',
	TIMEOUT: 'TIMEOUT',
	INTERNAL: 'INTERNAL',
} as const;

export type GraphQLErrorCode = (typeof GRAPHQL_ERROR_CODES)[keyof typeof GRAPHQL_ERROR_CODES];

/** A failure raised on the client. `code` is stable; the message is not. */
export class GraphQLClientError extends Error {
	readonly code: string;

	constructor(code: string, message: string, options?: ErrorOptions) {
		super(message, options);
		this.name = 'GraphQLClientError';
		this.code = code;
	}
}

function listHasCode(errors: unknown, code: string): boolean {
	return (
		Array.isArray(errors) &&
		errors.some((entry: { extensions?: { code?: unknown } } | null | undefined) => entry?.extensions?.code === code)
	);
}

// A refused HTTP request (401) carries the GraphQL errors in its body.
function bodyErrors(bodyText: string): unknown {
	try {
		return (JSON.parse(bodyText) as { errors?: unknown } | null)?.errors;
	} catch {
		return undefined;
	}
}

/**
 * Whether an error from Apollo Client, or a `GraphQLClientError`, carries `code`.
 *
 * Reads GraphQL errors, the body of a failed HTTP response and `GraphQLClientError.code`.
 */
export function hasErrorCode(error: unknown, code: GraphQLErrorCode | (string & {})): boolean {
	if (CombinedGraphQLErrors.is(error)) return listHasCode(error.errors, code);
	if (ServerError.is(error)) return listHasCode(bodyErrors(error.bodyText), code);
	return error instanceof GraphQLClientError && error.code === code;
}
