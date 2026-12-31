// The season outside, for the landscape.

export type Season = 'winter' | 'spring' | 'summer' | 'autumn'

const SEASONS: Season[] = ['winter', 'spring', 'summer', 'autumn']
/** Time zones where it is summer in January. */
const SOUTH = /^(Australia|Antarctica)\/|Auckland|Johannesburg|Sao_Paulo|Argentina|Buenos_Aires|Santiago|Montevideo|Asuncion|Maputo|Harare/

export function seasonAt(date: Date, zone = Intl.DateTimeFormat().resolvedOptions().timeZone ?? ''): Season {
  return SEASONS[Math.floor(((date.getMonth() + 1 + (SOUTH.test(zone) ? 6 : 0)) % 12) / 3)]
}

/** The last day of the year and the first. */
export const isNewYear = (date: Date) => (date.getMonth() === 11 && date.getDate() === 31) || (date.getMonth() === 0 && date.getDate() === 1)
