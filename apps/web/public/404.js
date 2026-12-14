// The not-found page (404.html) in Spanish when the missing URL is under
// /es/, or, outside /en/, when the browser prefers Spanish; its links then go
// to the Spanish pages. English is the page as written, and what a browser
// without JavaScript keeps.
(function () {
  var path = location.pathname;
  var spanish =
    /^\/es(\/|$)/.test(path) ||
    (!/^\/en(\/|$)/.test(path) && /^es\b/i.test((navigator.languages && navigator.languages[0]) || navigator.language || ''));
  if (!spanish) return;

  var ES = {
    title: 'Esta página no existe',
    lead: 'Puede que el enlace esté roto o que la página se haya movido. Tus archivos están a salvo: Vitela nunca los sube.',
    home: 'Abrir Vitela',
    tools: 'O ve directo a una herramienta',
    edit: 'Editar PDF',
    merge: 'Unir PDF',
    compress: 'Comprimir PDF',
    sign: 'Firmar PDF',
    split: 'Dividir PDF',
    toImage: 'PDF a imagen',
  };

  document.documentElement.lang = 'es';
  document.title = 'Página no encontrada · Vitela';
  document.querySelectorAll('[data-i18n]').forEach(function (node) {
    var text = ES[node.getAttribute('data-i18n')];
    if (text) node.textContent = text;
  });
  document.querySelectorAll('[data-href]').forEach(function (link) {
    var href = link.getAttribute('data-href');
    link.setAttribute('href', href === '/' ? '/es/' : '/es' + href);
  });
})();
