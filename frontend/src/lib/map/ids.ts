// Which map projection the board draws. Display only: nothing here touches the rules or protocol.

export const PROJECTION_IDS = ['classic', 'mercator', 'equal-earth', 'globe'] as const;

export type ProjectionId = (typeof PROJECTION_IDS)[number];

export const PROJECTION_LABELS: Readonly<Record<ProjectionId, string>> = {
	classic: 'Classic',
	mercator: 'Mercator',
	'equal-earth': 'Equal Earth',
	globe: 'Globe'
};

/** The map a player sees until they pick another one. */
export const DEFAULT_PROJECTION: ProjectionId = 'classic';

export const PROJECTION_STORAGE_KEY = 'pandemic:map-projection';

export function isProjectionId(value: unknown): value is ProjectionId {
	return typeof value === 'string' && (PROJECTION_IDS as readonly string[]).includes(value);
}

type Reader = Pick<Storage, 'getItem'>;
type Writer = Pick<Storage, 'setItem'>;

function defaultStorage(): Storage | null {
	try {
		return typeof localStorage === 'undefined' ? null : localStorage;
	} catch {
		return null;
	}
}

/** The saved choice, or the default when nothing valid is stored or storage cannot be read. */
export function readStoredProjection(storage: Reader | null = defaultStorage()): ProjectionId {
	if (!storage) return DEFAULT_PROJECTION;
	try {
		const raw = storage.getItem(PROJECTION_STORAGE_KEY);
		return isProjectionId(raw) ? raw : DEFAULT_PROJECTION;
	} catch {
		return DEFAULT_PROJECTION;
	}
}

/** Saves the choice; returns false when storage refused (the choice then lives in memory only). */
export function writeStoredProjection(id: ProjectionId, storage: Writer | null = defaultStorage()): boolean {
	if (!storage) return false;
	try {
		storage.setItem(PROJECTION_STORAGE_KEY, id);
		return true;
	} catch {
		return false;
	}
}
