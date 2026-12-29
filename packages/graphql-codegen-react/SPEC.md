# @pawells/graphql-codegen-react specification

## Exports

`plugin` and `validate`. Run the plugin with `typescript-operations` and `typed-document-node`. There are no options; `validate` requires `namingConvention: 'keep'`.

## Output

One hook per named operation, imported from `@apollo/client/react`:

| Operation | Hook | Takes | Returns |
| --- | --- | --- | --- |
| Query | `use<Name>Query` | `useQuery.Options` | `useQuery.Result` |
| Mutation | `use<Name>Mutation` | `useMutation.Options` | `useMutation.ResultTuple` |
| Subscription | `use<Name>Subscription` | `useSubscription.Options` | `useSubscription.Result` |

- Query and subscription options are required when the operation has a non-null variable without a default. A mutation requires its variables when it runs, even if the hook options already hold them.
- Generation fails on a repeated operation name, also across types. Anonymous operations are skipped.
