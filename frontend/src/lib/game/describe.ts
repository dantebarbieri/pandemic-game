// Plain-language descriptions of player actions, used for consent prompts.

import { diseaseName, eventName } from '#lib/game/info.ts';
import type { LogContext } from '#lib/game/log.ts';
import type { PlayerAction, PlayerCard } from '#lib/play/types.ts';

function cardText(card: PlayerCard, ctx: LogContext): string {
	if (card.type === 'City') return ctx.city(card.value);
	if (card.type === 'Event') return eventName(card.value);
	return 'an epidemic card';
}

export function describeAction(action: PlayerAction, ctx: LogContext): string {
	const c = ctx.city;
	const s = ctx.seat;
	switch (action.type) {
		case 'Move': {
			const pawn = `${s(action.target)}\u2019s pawn`;
			switch (action.mv.type) {
				case 'Drive':
					return `move ${pawn} to ${c(action.mv.to)} by road or sea`;
				case 'Direct':
					return `move ${pawn} to ${c(action.mv.to)} on a direct flight`;
				case 'Charter':
					return `move ${pawn} to ${c(action.mv.to)} on a charter flight`;
				case 'Shuttle':
					return `move ${pawn} to ${c(action.mv.to)} between research stations`;
				case 'OpsExpert':
					return `move ${pawn} to ${c(action.mv.to)}, discarding ${c(action.mv.discard)}`;
				case 'Join':
					return `move ${pawn} to join another pawn in ${c(action.mv.to)}`;
			}
			return pawn;
		}
		case 'BuildStation':
			return action.remove_from === null
				? 'build a research station'
				: `build a research station, taking the one in ${c(action.remove_from)}`;
		case 'Treat':
			return `treat the ${diseaseName(action.color).toLowerCase()} disease`;
		case 'ShareKnowledge':
			return `have ${s(action.giver)} give the ${c(action.city)} card to ${s(action.receiver)}`;
		case 'DiscoverCure':
			return `discover the ${diseaseName(action.color).toLowerCase()} cure`;
		case 'TakeEvent':
			return `set aside ${eventName(action.event)}`;
		case 'EndActions':
			return 'end the action phase';
		case 'PlayEvent': {
			const p = action.play;
			switch (p.type) {
				case 'Airlift':
					return `airlift ${s(p.target)}\u2019s pawn to ${c(p.to)}`;
				case 'Forecast':
					return 'play Forecast';
				case 'GovernmentGrant':
					return p.remove_from === null
						? `build a research station in ${c(p.to)} with a Government Grant`
						: `build a research station in ${c(p.to)} with a Government Grant, taking the one in ${c(p.remove_from)}`;
				case 'OneQuietNight':
					return 'play One Quiet Night';
				case 'ResilientPopulation':
					return `remove ${c(p.city)} from the infection discard pile`;
			}
			return 'play an event';
		}
		case 'Discard':
			return `discard ${cardText(action.card, ctx)}`;
		case 'Approve':
			return 'approve the request';
		case 'Decline':
			return 'decline the request';
		case 'CancelRequest':
			return 'withdraw the request';
		case 'ForecastOrder':
			return 'put the Forecast cards back';
		case 'PassWindow':
			return 'pass';
	}
}
