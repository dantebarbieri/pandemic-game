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
		case 'Undo':
			return 'take back the last step';
		case 'Reset':
			return 'reset the turn';
	}
}

/** Short past-tense wording for a step that was taken (or can be taken back), e.g. "drove to Atlanta". */
export function describeStep(action: PlayerAction, ctx: LogContext, actorSeat?: number): string {
	const c = ctx.city;
	const s = ctx.seat;
	switch (action.type) {
		case 'Move': {
			const mv = action.mv;
			const other = action.target !== actorSeat && actorSeat !== undefined ? ` (${s(action.target)}\u2019s pawn)` : '';
			const verb =
				mv.type === 'Drive'
					? 'drove'
					: mv.type === 'Direct'
						? 'flew direct'
						: mv.type === 'Charter'
							? 'took a charter flight'
							: mv.type === 'Shuttle'
								? 'took a shuttle flight'
								: mv.type === 'Join'
									? 'joined another pawn'
									: 'flew (operations)';
			return `${verb} to ${c(mv.to)}${other}`;
		}
		case 'BuildStation':
			return 'built a research station';
		case 'Treat':
			return `treated ${diseaseName(action.color).toLowerCase()}`;
		case 'ShareKnowledge':
			return `shared the ${c(action.city)} card (${s(action.giver)} to ${s(action.receiver)})`;
		case 'DiscoverCure':
			return `discovered the ${diseaseName(action.color).toLowerCase()} cure`;
		case 'TakeEvent':
			return `set aside ${eventName(action.event)}`;
		case 'PlayEvent': {
			const p = action.play;
			switch (p.type) {
				case 'Airlift':
					return `airlifted ${s(p.target)} to ${c(p.to)}`;
				case 'Forecast':
					return 'played Forecast';
				case 'GovernmentGrant':
					return `built a station in ${c(p.to)} (Government Grant)`;
				case 'OneQuietNight':
					return 'played One Quiet Night';
				case 'ResilientPopulation':
					return `played Resilient Population on ${c(p.city)}`;
			}
			return 'played an event';
		}
		case 'Discard':
			return `discarded ${cardText(action.card, ctx)}`;
		case 'ForecastOrder':
			return 'reordered the Forecast cards';
		case 'EndActions':
			return 'ended the turn';
		case 'Approve':
			return 'approved the request';
		case 'Decline':
			return 'declined the request';
		case 'CancelRequest':
			return 'withdrew the request';
		case 'PassWindow':
			return 'passed';
		case 'Undo':
			return 'took back a step';
		case 'Reset':
			return 'reset the turn';
	}
}
