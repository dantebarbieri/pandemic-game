import { redirect } from '@sveltejs/kit';

// The accounts site links to games in progress as `/rooms/<code>`.
export function load({ params }: { params: { code: string } }) {
	redirect(307, `/play/${encodeURIComponent(params.code)}`);
}
