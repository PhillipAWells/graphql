import { GraphQLClientError } from './errors.js';

const PROTOCOLS = {
	http: { secure: 'https:', plain: 'http:' },
	ws: { secure: 'wss:', plain: 'ws:' },
} as const;

// `URL` has already normalised short and numeric IPv4 forms.
function isLoopback(hostname: string): boolean {
	return hostname === 'localhost' || hostname === '[::1]' || /^127\.\d{1,3}\.\d{1,3}\.\d{1,3}$/.test(hostname);
}

/**
 * Throws unless `uri` can carry a token safely: TLS, or a loopback host, and no user info.
 *
 * The message never repeats the URI, which may hold a secret.
 *
 * @throws {GraphQLClientError} `INVALID_URI` or `INSECURE_URI`.
 */
export function assertSecureUri(uri: string, kind: keyof typeof PROTOCOLS): void {
	const { secure, plain } = PROTOCOLS[kind];
	const option = `${kind}Uri`;
	let url: URL;
	try {
		url = new URL(uri);
	} catch {
		throw new GraphQLClientError('INVALID_URI', `${option} is not an absolute URL`);
	}
	if (url.username !== '' || url.password !== '') {
		throw new GraphQLClientError('INSECURE_URI', `${option} must not contain user info`);
	}
	if (url.protocol === secure || (url.protocol === plain && isLoopback(url.hostname))) return;
	throw new GraphQLClientError('INSECURE_URI', `${option} must use ${secure}//, or ${plain}// to a loopback host`);
}
