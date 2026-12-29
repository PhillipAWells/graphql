import { lstatSync, realpathSync } from 'node:fs';
import { dirname, isAbsolute, relative, resolve, sep, win32 } from 'node:path';

const GLOB_CHARACTERS = /[*?{}[\]()|]/;

// Segments of a relative path that cannot climb out by its text alone.
function segmentsOf(path: string): string[] {
	if (path === '') throw new Error('Path is empty');
	// Both forms, so that a project file means the same on every system.
	if (isAbsolute(path) || win32.isAbsolute(path) || /^[A-Za-z]:/.test(path)) {
		throw new Error(`Path must be relative to the workspace root: ${path}`);
	}
	const segments = path.split(/[\\/]/);
	if (segments.includes('..')) throw new Error(`Path must not contain ".." segments: ${path}`);
	return segments;
}

function nearestExisting(path: string): string {
	// `lstat` finds a link even when its target is missing.
	if (lstatSync(path, { throwIfNoEntry: false })) return path;
	const parent = dirname(path);
	return parent === path ? path : nearestExisting(parent);
}

/**
 * Resolves a workspace-relative path that may not exist yet.
 *
 * @returns The absolute path.
 * @throws If it is absolute, has a `..` segment, or leaves the workspace through a link.
 */
export function resolveWorkspacePath(root: string, path: string): string {
	segmentsOf(path);
	const target = resolve(root, path);
	let real: string;
	try {
		real = realpathSync.native(nearestExisting(target));
	} catch (cause) {
		throw new Error(`Path cannot be resolved, for example a link to nothing: ${path}`, { cause });
	}
	const rest = relative(realpathSync.native(root), real);
	if (rest === '..' || rest.startsWith(`..${sep}`) || isAbsolute(rest)) throw new Error(`Path leaves the workspace: ${path}`);
	return target;
}

/**
 * Checks a workspace-relative glob. Its literal leading part is resolved like a path.
 *
 * @returns The glob unchanged.
 */
export function checkWorkspaceGlob(root: string, pattern: string): string {
	const segments = segmentsOf(pattern);
	// No negation, no URL, no `..` hidden in a group, no group that starts at a root.
	if (
		pattern.startsWith('!') ||
		pattern.includes('://') ||
		/[{(,|]\s*([\\/]|[A-Za-z]:)/.test(pattern) ||
		segments.some((segment) => GLOB_CHARACTERS.test(segment) && segment.includes('..'))
	) {
		throw new Error(`Unsupported glob: ${pattern}`);
	}
	const first = segments.findIndex((segment) => GLOB_CHARACTERS.test(segment));
	const literal = (first === -1 ? segments : segments.slice(0, first)).join('/');
	if (literal !== '') resolveWorkspacePath(root, literal);
	return pattern;
}
