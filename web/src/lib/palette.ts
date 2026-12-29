// Colors for projects and labels.

export const COLORS = {
  gray: '#8a9099',
  red: '#d5484a',
  orange: '#e07b2e',
  yellow: '#d3a11b',
  green: '#4f9d4a',
  teal: '#26968a',
  blue: '#3f83d6',
  purple: '#8a63cf',
  pink: '#cf5a9b',
  brown: '#96694c',
}
export const color = (name: string) => COLORS[name as keyof typeof COLORS] ?? COLORS.gray
