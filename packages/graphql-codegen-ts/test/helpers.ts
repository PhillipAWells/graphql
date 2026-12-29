import { generate } from '@graphql-codegen/cli';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

import * as subject from '../src/index.js';

export const SCHEMA = `
enum Color { RED BLUE }
input PostInput { text: String!, color: Color }
type Message { id: ID!, text: String!, color: Color }
type Query { me: String!, message(id: ID!): Message, messages(first: Int! = 10): [Message!]! }
type Mutation { postMessage(input: PostInput!): Message! }
type Subscription { messagePosted(color: Color): Message! }
`;

export const DOCUMENTS = `
query Me { me }
query getMessage($id: ID!) { message(id: $id) { ...Parts } }
query Messages($first: Int! = 5) { messages(first: $first) { id } }
mutation delete($input: PostInput!) { postMessage(input: $input) { id } }
subscription Posted($color: Color) { messagePosted(color: $color) { text } }
fragment Parts on Message { id text color }
`;

/** Runs the real Code Generator with the preset the Nx executor uses. */
export async function run(documents: string, config: Record<string, unknown> = {}): Promise<string> {
	const outputs = (await generate(
		{
			schema: SCHEMA,
			documents,
			silent: true,
			generates: { 'generated.ts': { plugins: ['typescript-operations', 'typed-document-node', 'subject'] } },
			config: { namingConvention: 'keep', useTypeImports: true, documentNodeImport: '@apollo/client#TypedDocumentNode', ...config },
			pluginLoader: async (name) => (name === 'subject' ? subject : import(`@graphql-codegen/${name.replace('@graphql-codegen/', '')}`)),
		},
		false,
	)) as { content: string }[];
	return outputs[0]!.content;
}

// Parsed library and dependency files, shared by every check in a test file.
const sources = new Map<string, ts.SourceFile | undefined>();

/** Strict type check of in-memory files that sit in this directory. Returns the messages. */
export function typeCheck(files: Record<string, string>): string[] {
	const directory = fileURLToPath(new URL('.', import.meta.url)).replaceAll('\\', '/');
	const virtual = new Map(Object.entries(files).map(([name, content]) => [`${directory}virtual/${name}`, content]));
	const options: ts.CompilerOptions = {
		strict: true,
		declaration: true,
		verbatimModuleSyntax: true,
		target: ts.ScriptTarget.ES2022,
		lib: ['lib.es2022.d.ts', 'lib.dom.d.ts'],
		module: ts.ModuleKind.ESNext,
		moduleResolution: ts.ModuleResolutionKind.Bundler,
		skipLibCheck: true,
		types: [],
		outDir: `${directory}virtual/out`,
	};
	const host = ts.createCompilerHost(options);
	const { fileExists, readFile, getSourceFile, directoryExists } = host;
	host.directoryExists = (path) => path.replace(/\/$/, '') === `${directory}virtual` || directoryExists!.call(host, path);
	host.fileExists = (path) => virtual.has(path) || fileExists.call(host, path);
	host.readFile = (path) => virtual.get(path) ?? readFile.call(host, path);
	host.getSourceFile = (path, version, ...rest) => {
		const content = virtual.get(path);
		if (content !== undefined) return ts.createSourceFile(path, content, version);
		if (!sources.has(path)) sources.set(path, getSourceFile.call(host, path, version, ...rest));
		return sources.get(path);
	};
	host.writeFile = () => undefined;
	const program = ts.createProgram([...virtual.keys()], options, host);
	// `emit` adds the errors that only declaration output reports.
	const diagnostics = [...ts.getPreEmitDiagnostics(program), ...program.emit().diagnostics];
	return diagnostics.map((diagnostic) => ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n'));
}
