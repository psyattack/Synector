(function () {
  var links = Array.prototype.slice.call(document.querySelectorAll("[data-release-download]"));
  if (!links.length || typeof fetch !== "function") {
    return;
  }

  function match(kind, name) {
    if (kind === "setup") {
      return /Setup-.*-Windows-x64\.exe$/i.test(name);
    }
    return /Windows-x64\.zip$/i.test(name);
  }

  fetch("https://api.github.com/repos/psyattack/Synector/releases/latest", {
    headers: { Accept: "application/vnd.github+json" }
  })
    .then(function (response) {
      return response.ok ? response.json() : null;
    })
    .then(function (release) {
      if (!release || !Array.isArray(release.assets)) {
        return;
      }
      links.forEach(function (link) {
        var kind = link.getAttribute("data-release-download");
        var asset = release.assets.find(function (item) {
          return item && item.browser_download_url && match(kind, item.name || "");
        });
        if (asset) {
          link.href = asset.browser_download_url;
        }
      });
    })
    .catch(function () {});
})();
