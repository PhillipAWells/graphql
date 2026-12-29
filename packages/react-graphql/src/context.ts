import { GraphQLClientError, type IGraphQLClient } from '@pawells/graphql-common';
import { createContext, useContext } from 'react';

export const GraphQLContext = createContext<IGraphQLClient | null>(null);

export function useGraphQL(): IGraphQLClient {
	const value = useContext(GraphQLContext);
	if (!value) throw new GraphQLClientError('CONTEXT_NOT_FOUND', 'This hook must be used inside GraphQLProvider');
	return value;
}
