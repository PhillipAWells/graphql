import type { ResolvedConfig } from './config.js';

export interface IOperation {
	name: string;
	type: 'query' | 'mutation' | 'subscription';
	/** Whether any variable is non-null without a default. */
	requiresVariables: boolean;
}

export const IMPORTS = "import type { ApolloClient, TypedDocumentNode } from '@apollo/client';";

const GROUPS = [
	{ type: 'query', member: 'queries', method: 'query', key: 'query' },
	{ type: 'mutation', member: 'mutations', method: 'mutate', key: 'mutation' },
	{ type: 'subscription', member: 'subscriptions', method: 'subscribe', key: 'query' },
] as const;

function emitMethod(operation: IOperation, group: (typeof GROUPS)[number], errorPolicy: string): string {
	const document = `${operation.name}Document`;
	const parameter = `variables${operation.requiresVariables ? '' : '?'}: ApolloVariablesOf<typeof ${document}>`;
	const variables = operation.requiresVariables ? 'variables' : '...(variables && { variables })';
	return [
		`\t\t${operation.name}: (${parameter}) =>`,
		`\t\t\tthis.client.${group.method}({ ${group.key}: ${document}, ${variables}, errorPolicy: '${errorPolicy}' }),`,
	].join('\n');
}

/** Returns the wrapper class. It refers to the `<name>Document` of each operation. */
export function emit(operations: readonly IOperation[], { wrapperClassName, errorPolicy }: ResolvedConfig): string {
	const members = GROUPS.map((group) => {
		const methods = operations.filter(({ type }) => type === group.type).map((operation) => emitMethod(operation, group, errorPolicy));
		return methods.length === 0 ? `\treadonly ${group.member} = {};` : `\treadonly ${group.member} = {\n${methods.join('\n')}\n\t};`;
	});
	const helper = operations.length
		? 'type ApolloVariablesOf<T> = T extends TypedDocumentNode<unknown, infer TVariables> ? TVariables : never;\n\n'
		: '';
	return `${helper}export class ${wrapperClassName} {
	readonly client: ApolloClient;

	constructor(client: ApolloClient) {
		this.client = client;
	}

${members.join('\n\n')}
}
`;
}
