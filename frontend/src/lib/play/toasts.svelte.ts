export type ToastKind = 'error' | 'info' | 'success';

export interface Toast {
	id: number;
	kind: ToastKind;
	text: string;
}

class ToastStore {
	items = $state<Toast[]>([]);
	#next = 1;

	push(kind: ToastKind, text: string, ms = 6000): number {
		const id = this.#next++;
		this.items = [...this.items.slice(-3), { id, kind, text }];
		if (ms > 0 && typeof setTimeout !== 'undefined') setTimeout(() => this.dismiss(id), ms);
		return id;
	}

	error(text: string) {
		return this.push('error', text, 8000);
	}

	info(text: string) {
		return this.push('info', text, 4000);
	}

	dismiss(id: number) {
		this.items = this.items.filter((t) => t.id !== id);
	}

	clear() {
		this.items = [];
	}
}

export const toasts = new ToastStore();
