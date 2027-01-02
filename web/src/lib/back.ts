/** What the link back from the sign-in page says. The server only accepts good addresses. */
export const backText = ({ back_url, back_text }: { back_url: string; back_text?: string }) =>
  back_text || `Back to ${new URL(back_url).host.replace(/^www\./, '')}`
