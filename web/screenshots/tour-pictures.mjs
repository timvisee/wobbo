// Writes pictures for the tour. They go in the repository each time, so one that looks the
// same as before stays as it is.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

export const FOLDER = fileURLToPath(new URL('../../website/tour/', import.meta.url))
const WIDTHS = { computer: 1920, android: 640, iphone: 640 }
/** How much of it can differ, such as by the minute on a clock. */
const SAME = 0.0005

/** @param {import('@playwright/test').Page} blank To draw in. */
export async function save(blank, png, device, id, dark) {
  const file = `${FOLDER}${device}/${id}${dark ? '-dark' : ''}.webp`
  const before = existsSync(file) ? readFileSync(file).toString('base64') : null
  const webp = await blank.evaluate(async ({ png, before, most, same }) => {
    const load = async (url) => {
      const image = new Image()
      image.src = url
      await image.decode()
      return image
    }
    const image = await load(`data:image/png;base64,${png}`)
    const width = Math.min(most, image.width), height = Math.round((image.height * width) / image.width)
    const draw = (image) => {
      const canvas = Object.assign(document.createElement('canvas'), { width, height })
      const context = canvas.getContext('2d', { willReadFrequently: true })
      context.imageSmoothingQuality = 'high'
      context.drawImage(image, 0, 0, width, height)
      return { canvas, pixels: context.getImageData(0, 0, width, height).data }
    }
    const now = draw(image)
    if (before) {
      const old = await load(`data:image/webp;base64,${before}`)
      if (old.width === width && old.height === height) {
        const { pixels } = draw(old)
        let differs = 0
        for (let i = 0; i < pixels.length; i += 4) if (Math.abs(pixels[i] - now.pixels[i]) + Math.abs(pixels[i + 1] - now.pixels[i + 1]) + Math.abs(pixels[i + 2] - now.pixels[i + 2]) > 90) differs++
        if (differs / (width * height) < same) return null
      }
    }
    return now.canvas.toDataURL('image/webp', 0.84).split(',')[1]
  }, { png: png.toString('base64'), before, most: WIDTHS[device], same: SAME })
  if (!webp) return
  mkdirSync(`${FOLDER}${device}`, { recursive: true })
  writeFileSync(file, Buffer.from(webp, 'base64'))
}
