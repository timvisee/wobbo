// Features that people can do without. Turning one off hides the ways to start
// using it. What already uses it keeps working, and can still be changed: that may
// be set up by someone else in a shared project.

export const FEATURES = {
  plan: { icon: 'sun', name: 'Plan my day', about: 'Go through your tasks and pick what to do today', on: true },
  templates: { icon: 'template', name: 'Templates', about: 'Save projects and tasks to use them again, such as a packing list', on: true },
  chores: { icon: 'repeat', name: 'Chores', about: 'Take turns with others, and repeat roughly every so often', on: true },
  waiting: { icon: 'wait', name: 'Waiting tasks', about: 'Hide a task until a day, or until another task is done', on: true },
  statistics: { icon: 'chart', name: 'Statistics', about: 'See how much you complete, with a daily goal', on: true },
  sync: { icon: 'repeat', name: 'Keep in sync', about: 'Follow projects in your account at another app, set it up under Your data', on: false },
} as const satisfies Record<string, { icon: string; name: string; about: string; /** For everyone who didn't choose. */ on: boolean }>

export type Feature = keyof typeof FEATURES

/** Only what someone chose, so that the rest follows when a default changes. */
export type FeatureSettings = { [Name in Feature as `feature_${Name}`]?: boolean }

export const isOn = (settings: FeatureSettings | undefined, feature: Feature): boolean => settings?.[`feature_${feature}`] ?? FEATURES[feature].on
