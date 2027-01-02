// Begins with the device that someone uses, unless the address says something else.
{
  const asked = new URLSearchParams(location.search).get('on')
  const agent = navigator.userAgent
  const own = /Android/.test(agent) ? 'android' : /iPhone|iPod/.test(agent) ? 'iphone' : 'computer'
  document.documentElement.dataset.device = ['computer', 'android', 'iphone'].includes(asked) ? asked : own
}
