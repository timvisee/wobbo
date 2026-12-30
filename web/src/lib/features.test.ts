import { describe, expect, it } from 'vitest'
import { FEATURES, isOn, type Feature } from './features'
import { parse } from './quickadd'

describe('features', () => {
  it('follow the default until someone chooses', () => {
    for (const feature of Object.keys(FEATURES) as Feature[]) {
      expect(isOn(undefined, feature)).toBe(FEATURES[feature].on)
      expect(isOn({}, feature)).toBe(FEATURES[feature].on)
      expect(isOn({ [`feature_${feature}`]: false }, feature)).toBe(false)
      expect(isOn({ [`feature_${feature}`]: true }, feature)).toBe(true)
    }
  })

  it('change what words mean', () => {
    const today = '2026-03-02'
    expect(parse('Vacuum every ~2 weeks', { today }).recurrence).toContain('FLEX=1')
    const strict = parse('Vacuum every ~2 weeks', { today, flexible: false })
    expect(strict).toMatchObject({ content: 'Vacuum', recurrence: parse('Vacuum every 2 weeks', { today }).recurrence })
    expect(parse('Call wait until friday', { today, waiting: false }).wait_until).toBeUndefined()
  })
})
