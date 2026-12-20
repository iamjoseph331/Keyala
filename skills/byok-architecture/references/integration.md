# Check one request end to end

Draw the path from input to model and back. Mark where a credential can be used, where text is readable, and who can stop the next charge. The provider receives submitted content. The calling app usually sees both input and output even when a proxy hides the provider key.

## Threats that change the choice

- **Personal browser tool.** A dependency or injected script can read a pasted key before storage. Memory-only handling limits persistence. It cannot isolate the key from page code. Check the provider's client rules first. For example, [OpenAI recommends a backend](https://help.openai.com/en/articles/5112595-best-practices-for-api-key-safety). Never bundle a shared provider secret.
- **Hosted batch worker.** A tenant mix-up could spend another customer's balance. Resolve the credential from authenticated tenant identity, restrict worker access, and test cross-tenant denial. Keep secrets out of traces, error reports and queues. Verify rotation and deletion against queued work. Encryption at rest still leaves a decrypting worker in scope.
- **Delegated calls.** A stolen bearer grant can exercise its remaining authority. Scope by caller and provider, protect the token, cap spend and check revocation before dispatch. Test a revoked pending request. Revocation cannot recall a request already forwarded. Check whether OAuth issues a scoped token or another reusable key.
- **Phone review.** Show the actual destination, model, full payload and estimated charge. A changed payload needs fresh consent. Treat a cost estimate as uncertain. If review is mandatory, keep per-call approval and reject silent fallback to a different credential. Check retention of prompts, tool results and responses with every operator.

## Compatibility before cutover

Record the exact endpoint, model, streaming mode, tools, modalities, timeout and cancellation behavior the app needs. Test representative fixtures against a mock. A matching SDK method alone establishes little about event formats, usage accounting or retries.

For a Keyala app, use the [app contract](https://github.com/iamjoseph331/Keyala/blob/dev/docs/PLAN.md) for the target version. The app receives a grant after connection. For example, send a chat request to `POST /v1/openai/chat/completions` with the grant as bearer credential. For a pending 202, poll `GET /v1/requests/{id}` with the original request ID. Stop on denial (403). On an ambiguous timeout reconcile status before retrying to avoid duplicate charges. Keep pending work distinct from completed output.

Keyala For Agents handles agent requests through a separate grant flow. This skill only advises on architecture. The bundled simulation covers ordinary app decisions. It verifies neither agent availability in a given deployment nor real device pairing. Confirm the target environment and full flow separately.
