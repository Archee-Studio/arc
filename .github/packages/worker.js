const PAGES = "https://archee-studio.github.io/arc";
const FILE = /^\/(?:apt|rpm)\/pool\/([a-z][a-z0-9-]*)\/([0-9][0-9a-z.-]*)\/([A-Za-z0-9][A-Za-z0-9._-]*)$/;

export default {
  fetch(request) {
    const { pathname } = new URL(request.url);
    if (!["GET", "HEAD"].includes(request.method)) return new Response("read only\n", { status: 405 });
    if (pathname === "/") return Response.redirect("https://github.com/Archee-Studio/arc/blob/main/docs/install.md", 302);
    const file = FILE.exec(pathname);
    if (file) {
      const [, tool, version, name] = file;
      return Response.redirect(`https://github.com/Archee-Studio/${tool}/releases/download/v${version}/${name}`, 302);
    }
    return fetch(`${PAGES}${pathname}`, { method: request.method, headers: request.headers });
  },
};
