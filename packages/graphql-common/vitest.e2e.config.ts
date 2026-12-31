import { defineConfig } from 'vitest/config';

// The TypeScript client against the Rust example server. Needs Cargo and built
// packages, so the default test run leaves it out.
export default defineConfig({
	test: {
		include: ['e2e/**/*.e2e.test.ts'],
		testTimeout: 30_000,
		// The first build of the server.
		hookTimeout: 900_000,
	},
});
