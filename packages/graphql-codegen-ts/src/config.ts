/** Configuration of the plugin. */
export interface IApolloWrapperConfig {
	/** Name of the generated class. Default `ApolloWrapper`. */
	wrapperClassName?: string;
	/** `errorPolicy` of every generated call. Default `none`. */
	errorPolicy?: 'none' | 'all' | 'ignore';
}

export type ResolvedConfig = Required<IApolloWrapperConfig>;

const ERROR_POLICIES: readonly unknown[] = ['none', 'all', 'ignore'];

// Words that cannot name a class, and names the generated file already uses.
const RESERVED = new Set(
	(
		'arguments await break case catch class const continue debugger default delete do else enum eval export extends ' +
		'false finally for function if implements import in instanceof interface let new null package private protected ' +
		'public return static super switch this throw true try typeof var void while with yield ' +
		'any bigint boolean never number object string symbol undefined unknown ' +
		'ApolloClient TypedDocumentNode DocumentNode ApolloVariablesOf Exact Incremental'
	).split(' '),
);

/** Validates every value that reaches the generated source. */
export function resolveConfig(config: Record<string, unknown> | undefined): ResolvedConfig {
	const wrapperClassName = config?.['wrapperClassName'] ?? 'ApolloWrapper';
	if (typeof wrapperClassName !== 'string' || !/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(wrapperClassName) || RESERVED.has(wrapperClassName)) {
		throw new Error(`Invalid wrapperClassName ${JSON.stringify(wrapperClassName)}: use an identifier that is not reserved`);
	}
	const errorPolicy = config?.['errorPolicy'] ?? 'none';
	if (!ERROR_POLICIES.includes(errorPolicy)) {
		throw new Error(`Invalid errorPolicy ${JSON.stringify(errorPolicy)}: use none, all or ignore`);
	}
	return { wrapperClassName, errorPolicy: errorPolicy as ResolvedConfig['errorPolicy'] };
}
