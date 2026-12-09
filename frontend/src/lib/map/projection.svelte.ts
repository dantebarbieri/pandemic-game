import { DEFAULT_PROJECTION, PROJECTION_STORAGE_KEY, isProjectionId, readStoredProjection, writeStoredProjection, type ProjectionId } from './ids';

export type { ProjectionId } from './ids';

class ProjectionStore {
	id = $state<ProjectionId>(DEFAULT_PROJECTION);
	#started = false;

	constructor() {
		this.id = readStoredProjection();
	}

	/** Picks a map and remembers it; when storage fails the choice still holds for this page. */
	set(next: ProjectionId) {
		this.id = next;
		writeStoredProjection(next);
	}

	/** Idempotent. Follows a change made in another tab. */
	start() {
		if (this.#started || typeof window === 'undefined') return;
		this.#started = true;
		this.id = readStoredProjection();
		window.addEventListener('storage', (e) => {
			if (e.key !== PROJECTION_STORAGE_KEY && e.key !== null) return;
			this.id = isProjectionId(e.newValue) ? e.newValue : readStoredProjection();
		});
	}
}

/** The map projection preference, shared by every board. */
export const projection = new ProjectionStore();
