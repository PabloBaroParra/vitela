// The not-found page (404.html) in Spanish when the missing URL is under
// /es/, or, outside /en/, when the browser prefers Spanish. Under a language
// prefix its links keep that prefix, so they lead to pages in the language
// the visitor was reading (an unprefixed page follows the browser instead).
// English is the page as written, and what a browser without JavaScript
// keeps.
(function () {
  var path = location.pathname;
  var prefix = /^\/es(\/|$)/.test(path) ? '/es' : /^\/en(\/|$)/.test(path) ? '/en' : '';

  // Each link names its route (data-route); the URL comes from this table,
  // never from the page's own text.
  var ROUTES = {
    home: '/',
    edit: '/edit',
    merge: '/merge',
    compress: '/compress',
    sign: '/sign',
    split: '/split',
    'pdf-to-image': '/pdf-to-image',
  };
  if (prefix) {
    document.querySelectorAll('[data-route]').forEach(function (link) {
      var route = Object.prototype.hasOwnProperty.call(ROUTES, link.getAttribute('data-route'))
        ? ROUTES[link.getAttribute('data-route')]
        : null;
      if (route) link.setAttribute('href', prefix + route);
    });
  }

  var browserLanguage = (navigator.languages && navigator.languages[0]) || navigator.language || '';
  var spanish = prefix === '/es' || (prefix === '' && /^es\b/i.test(browserLanguage));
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
})();
