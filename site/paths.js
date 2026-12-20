const feedback = document.querySelector('.feedback');
let messageTimer;
for (const button of document.querySelectorAll('.copy')) {
  button.hidden = false;
  button.addEventListener('click', async () => {
    const code = button.closest('.snippet, .teach').querySelector('code');
    try {
      await navigator.clipboard.writeText(code.textContent);
      feedback.textContent = feedback.dataset.ok;
    } catch {
      code.hidden = false;
      const range = document.createRange();
      range.selectNodeContents(code);
      getSelection().removeAllRanges();
      getSelection().addRange(range);
      feedback.textContent = feedback.dataset.error;
    }
    clearTimeout(messageTimer);
    messageTimer = setTimeout(() => { feedback.textContent = ''; }, 3000);
  });
}

for (const pre of document.querySelectorAll('.snippet pre')) {
  const update = () => pre.parentNode.classList.toggle('more', pre.scrollLeft + pre.clientWidth < pre.scrollWidth - 1);
  pre.addEventListener('scroll', update, { passive: true });
  new ResizeObserver(update).observe(pre);
  document.fonts.ready.then(update);
}

const sections = [...document.querySelectorAll('.rail a')].map(link => ({
  link, section: document.getElementById(link.hash.slice(1))
}));
if (sections.length) {
  function highlight() {
    const active = sections.findLast(item => item.section.getBoundingClientRect().top <= 100) || sections[0];
    for (const { link } of sections) {
      if (link === active.link) link.setAttribute('aria-current', 'location');
      else link.removeAttribute('aria-current');
    }
  }
  addEventListener('scroll', highlight, { passive: true });
  addEventListener('resize', highlight);
  highlight();
}
