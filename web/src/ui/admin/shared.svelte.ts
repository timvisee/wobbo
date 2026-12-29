export interface Person { id: string; name: string }

/** Whose entries the log shows. Set from the list of people as well. */
export const log = $state({ person: undefined as Person | undefined })
