import type { PluginFunction, PluginValidateFn, Types } from '@graphql-codegen/plugin-helpers';

interface IOperation {
	name: string;
	type: 'query' | 'mutation' | 'subscription';
	requiresVariables: boolean;
}

const SUFFIXES = { query: 'Query', mutation: 'Mutation', subscription: 'Subscription' } as const;

// Read from the `TypedDocumentNode`, so type naming options of other plugins do not matter.
const HELPERS = `type ApolloDataOf<T> = T extends { __apiType?: (variables: never) => infer TData } ? TData : never;
type ApolloVariablesOf<T> = T extends { __apiType?: (variables: infer TVariables) => unknown } ? TVariables : never;`;

function collectOperations(documents: readonly Types.DocumentFile[]): IOperation[] {
	const operations = new Map<string, IOperation>();
	for (const { document } of documents) {
		for (const definition of document?.definitions ?? []) {
			if (definition.kind !== 'OperationDefinition' || !definition.name) continue;
			const name = definition.name.value;
			// Also across types: two would share one `<name>Document`.
			if (operations.has(name)) throw new Error(`Duplicate operation name ${name}`);
			const requiresVariables = (definition.variableDefinitions ?? []).some(
				(variable) => variable.type.kind === 'NonNullType' && !variable.defaultValue,
			);
			operations.set(name, { name, type: definition.operation, requiresVariables });
		}
	}
	return [...operations.values()];
}

function emitHook({ name, type, requiresVariables }: IOperation): string {
	const suffix = SUFFIXES[type];
	const document = `${name}Document`;
	const hook = `use${suffix}`;
	const data = `ApolloDataOf<typeof ${document}>`;
	const types = `${data}, ApolloVariablesOf<typeof ${document}>`;
	// A mutation takes its variables when it runs, not when the hook is called.
	const parameter = `options${type !== 'mutation' && requiresVariables ? '' : '?'}: ${hook}.Options<${types}>`;
	const result =
		type === 'query'
			? `useQuery.Result<${types}>`
			: type === 'mutation'
				? `useMutation.ResultTuple<${types}>`
				: `useSubscription.Result<${data}>`;
	// Without type arguments, `useMutation` would take `options.variables` as already given.
	const typeArguments = type === 'mutation' ? `<${types}>` : '';
	return `export function use${name}${suffix}(${parameter}): ${result} {
	return ${hook}${typeArguments}(${document}, options);
}
`;
}

/** Generates one hook per named operation. Run it after `typescript-operations` and `typed-document-node`. */
export const plugin: PluginFunction<Record<string, unknown>, Types.ComplexPluginOutput> = (_schema, documents) => {
	const operations = collectOperations(documents);
	if (operations.length === 0) return { content: '' };
	const hooks = Object.entries(SUFFIXES)
		.filter(([type]) => operations.some((operation) => operation.type === type))
		.map(([, suffix]) => `use${suffix}`);
	return {
		prepend: [`import { ${hooks.join(', ')} } from '@apollo/client/react';`],
		content: `${HELPERS}\n\n${operations.map(emitHook).join('\n')}`,
	};
};

/** Fails before generation when the configuration cannot produce a working file. */
export const validate: PluginValidateFn<Record<string, unknown>> = (_schema, _documents, config) => {
	// The other plugins derive names from operation names; only `keep` leaves them as written.
	if (config?.['namingConvention'] !== 'keep') {
		throw new Error("@pawells/graphql-codegen-react requires namingConvention: 'keep'");
	}
};
