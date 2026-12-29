import type { PluginFunction, PluginValidateFn, Types } from '@graphql-codegen/plugin-helpers';

import { resolveConfig, type IApolloWrapperConfig } from './config.js';
import { emit, IMPORTS, type IOperation } from './emit.js';

// Each would replace or lose a member of the object that holds the methods.
const FORBIDDEN_NAMES = new Set(['constructor', '__proto__']);

function collectOperations(documents: readonly Types.DocumentFile[]): IOperation[] {
	const operations = new Map<string, IOperation>();
	for (const { document } of documents) {
		for (const definition of document?.definitions ?? []) {
			if (definition.kind !== 'OperationDefinition' || !definition.name) continue;
			const name = definition.name.value;
			if (FORBIDDEN_NAMES.has(name)) throw new Error(`Operation name ${name} is not allowed`);
			if (operations.has(name)) throw new Error(`Duplicate operation name ${name}`);
			const requiresVariables = (definition.variableDefinitions ?? []).some(
				(variable) => variable.type.kind === 'NonNullType' && !variable.defaultValue,
			);
			operations.set(name, { name, type: definition.operation, requiresVariables });
		}
	}
	return [...operations.values()];
}

/** Generates the wrapper class. Run it after `typescript-operations` and `typed-document-node`. */
export const plugin: PluginFunction<IApolloWrapperConfig & Record<string, unknown>, Types.ComplexPluginOutput> = (
	_schema,
	documents,
	config,
) => {
	const resolved = resolveConfig(config);
	const operations = collectOperations(documents);
	const wrapper = operations.find(({ name }) => `${name}Document` === resolved.wrapperClassName);
	if (wrapper) throw new Error(`wrapperClassName ${resolved.wrapperClassName} collides with operation ${wrapper.name}`);
	return { prepend: [IMPORTS], content: emit(operations, resolved) };
};

/** Fails before generation when the configuration cannot produce a working file. */
export const validate: PluginValidateFn<Record<string, unknown>> = (_schema, _documents, config) => {
	// The other plugins derive names from operation names; only `keep` leaves them as written.
	if (config?.['namingConvention'] !== 'keep') {
		throw new Error("@pawells/graphql-codegen-ts requires namingConvention: 'keep'");
	}
	resolveConfig(config);
};
