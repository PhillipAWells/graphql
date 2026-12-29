# @pawells/graphql-codegen-ts specification

## Exports

`plugin`, `validate` and the type `IApolloWrapperConfig`. Run the plugin with `typescript-operations` and `typed-document-node`.

## Config

| Option | Default | Meaning |
| --- | --- | --- |
| `namingConvention` | none | Must be `keep`; `validate` rejects anything else |
| `wrapperClassName` | `ApolloWrapper` | A non-reserved identifier |
| `errorPolicy` | `none` | `none`, `all` or `ignore`, for every call |

With `all` or `ignore`, check `result.error` yourself: calls do not reject on GraphQL errors.

## Output

```ts
class ApolloWrapper {
	constructor(client: ApolloClient);
	readonly client: ApolloClient;
	readonly queries;       // <Name>(variables) => client.query
	readonly mutations;     // <Name>(variables) => client.mutate
	readonly subscriptions; // <Name>(variables) => the client.subscribe Observable
}
```

- `variables` is required when an operation has a non-null variable without a default.
- Variable and result types are those of `<Name>Document`.
- Anonymous operations are skipped.
- Generation fails on a repeated operation name (also across types), on `constructor` or `__proto__`, and on a class name equal to a document name.
