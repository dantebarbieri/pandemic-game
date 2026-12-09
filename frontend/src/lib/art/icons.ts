// Original 24x24 line icons (stroke = currentColor) drawn for this project, plus role emblems.
// Values are static SVG fragments; `Icon.svelte` renders them with {@html}, so never put user text in here.

export const ICONS = {
	move: '<path d="M4 12h15"/><path d="m13 6 6 6-6 6"/>',
	build: '<path d="M3.5 11 12 4l8.5 7"/><path d="M5.5 10v10h13V10"/><path d="M12 12.5v4M10 14.5h4"/>',
	treat: '<path d="M9.5 3.5h5v6h6v5h-6v6h-5v-6h-6v-5h6z"/>',
	share: '<path d="M4 8h14"/><path d="m14.5 4.5 3.5 3.5-3.5 3.5"/><path d="M20 16H6"/><path d="M9.5 12.5 6 16l3.5 3.5"/>',
	cure: '<path d="M9 3.5h6"/><path d="M10 3.5v5.2l-4.7 8.6A2 2 0 0 0 7 20.5h10a2 2 0 0 0 1.7-3.2L14 8.7V3.5"/><path d="M7.6 15h8.8"/>',
	event: '<path d="m12 3.2 2.7 5.5 6 .9-4.4 4.2 1.1 6-5.4-2.9-5.4 2.9 1.1-6-4.4-4.2 6-.9z"/>',
	end: '<path d="M5.5 21V4"/><path d="M5.5 4.5h12l-2.6 4 2.6 4h-12"/>',
	plane:
		'<path d="M12 2.8c1 0 1.7 1 1.7 2.4v4.4l7.3 4.6v2.2l-7.3-2.2v4.2l2 1.6v1.8L12 20.4l-3.7 1.4v-1.8l2-1.6v-4.2L3 16.8v-2.2l7.3-4.6V5.2c0-1.4.7-2.4 1.7-2.4z"/>',
	skull:
		'<path d="M12 3.3c-4.2 0-7 2.8-7 6.6 0 2.3 1.1 3.9 2.6 4.9V18h8.8v-3.2c1.5-1 2.6-2.6 2.6-4.9 0-3.8-2.8-6.6-7-6.6z"/><circle cx="9.2" cy="10.4" r="1.4"/><circle cx="14.8" cy="10.4" r="1.4"/><path d="M12 12.6v1.6M10 18v2.4M14 18v2.4"/>',
	cards: '<rect x="4.5" y="7" width="11" height="14" rx="2"/><path d="M8.5 4h9a2 2 0 0 1 2 2v11"/>',
	virus:
		'<circle cx="12" cy="12" r="4.2"/><path d="M12 2.8v3M12 18.2v3M2.8 12h3M18.2 12h3M5.5 5.5l2.1 2.1M16.4 16.4l2.1 2.1M18.5 5.5l-2.1 2.1M7.6 16.4l-2.1 2.1"/>',
	copy: '<rect x="8.5" y="8.5" width="12" height="12" rx="2.5"/><path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>',
	link: '<path d="M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1 1"/><path d="M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1-1"/>',
	check: '<path d="m4.5 12.5 5 5 10-11"/>',
	x: '<path d="m6 6 12 12M18 6 6 18"/>',
	plus: '<path d="M12 5v14M5 12h14"/>',
	minus: '<path d="M5 12h14"/>',
	info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.6v.2"/>',
	warn: '<path d="M12 3.8 21.2 20H2.8z"/><path d="M12 10v4.5M12 17.4v.2"/>',
	users:
		'<circle cx="9" cy="8.5" r="3.3"/><path d="M2.8 20c.4-3.6 3-5.5 6.2-5.5s5.8 1.9 6.2 5.5"/><path d="M16 5.5a3.2 3.2 0 0 1 0 6"/><path d="M18.2 14.8c1.7.7 2.8 2.3 3 5.2"/>',
	eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>',
	clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5.5l3.5 2"/>',
	undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
	reset: '<path d="M4.5 12a7.5 7.5 0 1 0 2.4-5.5"/><path d="M4.5 4v4.5H9"/>',
	moon: '<path d="M20 14.2A8.5 8.5 0 0 1 9.8 4a8.5 8.5 0 1 0 10.2 10.2z"/>',
	shield: '<path d="M12 3 4.5 6v5.6c0 4.4 3 7.9 7.5 9.4 4.5-1.5 7.5-5 7.5-9.4V6z"/>',
	coin: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v9M9.5 9.7c0-1 1-1.7 2.5-1.7s2.5.7 2.5 1.7c0 2.4-5 1.2-5 3.6 0 1 1 1.7 2.5 1.7s2.5-.7 2.5-1.7"/>',
	globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.6 2.6 3.8 5.6 3.8 9s-1.2 6.4-3.8 9c-2.6-2.6-3.8-5.6-3.8-9S9.4 5.6 12 3z"/>',
	sun: '<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M18.4 5.6 17 7M7 17l-1.4 1.4"/>',
	auto: '<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5v17"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor"/>',
	gear: '<circle cx="12" cy="12" r="3"/><path d="M12 3.2v2.4M12 18.4v2.4M3.2 12h2.4M18.4 12h2.4M5.8 5.8l1.7 1.7M16.5 16.5l1.7 1.7M18.2 5.8l-1.7 1.7M7.5 16.5l-1.7 1.7"/>',
	station: '<path d="M4 20.5h16"/><path d="M6 20.5v-9l6-4.5 6 4.5v9"/><path d="M12 11v5M9.5 13.5h5"/>',
	pin: '<path d="M12 21s6.5-5.8 6.5-11A6.5 6.5 0 0 0 5.5 10c0 5.2 6.5 11 6.5 11z"/><circle cx="12" cy="10" r="2.4"/>',
	hourglass: '<path d="M6.5 3.5h11M6.5 20.5h11"/><path d="M7.5 3.5c0 4 4.5 5.4 4.5 8.5S7.5 16.5 7.5 20.5M16.5 3.5c0 4-4.5 5.4-4.5 8.5s4.5 4.5 4.5 8.5"/>',
	trash: '<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.8 13h9.4l.8-13M10 11v5.5M14 11v5.5"/>',
	sort: '<path d="M7 4v16M3.8 7.2 7 4l3.2 3.2M17 20V4M13.8 16.8 17 20l3.2-3.2"/>',

	/* role emblems */
	'role-planner':
		'<rect x="4" y="9" width="16" height="11" rx="2"/><path d="M4 12.5h16M10 15.5h4"/><path d="M12 3.5v6M9.3 6.3 12 3.5l2.7 2.8"/>',
	'role-dispatcher':
		'<circle cx="12" cy="12" r="2.4"/><circle cx="12" cy="12" r="6.2"/><path d="M12 2.5v3.3M12 18.2v3.3M2.5 12h3.3M18.2 12h3.3"/>',
	'role-medic': '<path d="M12 20.5C5 15.4 3 12 3 8.6A4.6 4.6 0 0 1 12 7a4.6 4.6 0 0 1 9 1.6c0 3.4-2 6.8-9 11.9z"/><path d="M12 9.5v5M9.5 12h5"/>',
	'role-ops': '<path d="m14.5 5.2 4.3 4.3-9.6 9.6H4.9v-4.3z"/><path d="m13 6.7 4.3 4.3M3.5 20.5h17"/>',
	'role-quarantine':
		'<path d="M12 3 4.5 6v5.6c0 4.4 3 7.9 7.5 9.4 4.5-1.5 7.5-5 7.5-9.4V6z"/><path d="M8.6 12h6.8"/>',
	'role-researcher': '<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5.5 5.5M8 10.5h5M10.5 8v5"/>',
	'role-scientist':
		'<ellipse cx="12" cy="12" rx="9" ry="3.8" transform="rotate(35 12 12)"/><ellipse cx="12" cy="12" rx="9" ry="3.8" transform="rotate(-35 12 12)"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/>'
} as const;

export type IconName = keyof typeof ICONS;
