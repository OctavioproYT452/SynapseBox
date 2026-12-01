#!/usr/bin/env bash
# Instalador de SynapseBox para Linux: detecta tu distribución, instala lo necesario (pide la contraseña de sudo solo si hace falta),
# clona el repositorio, compila la app para tu equipo y la instala con su icono en el menú y el comando «sbox».
#
#   bash synapsebox-installer.sh                   instala para tu usuario (~/.local)
#   curl -fsSL https://raw.githubusercontent.com/OctavioproYT452/SynapseBox/HEAD/APPS/Linux/synapsebox-installer.sh | bash
# Opciones:  -y, --yes (no preguntar)   --service (sincronizar en segundo plano)   --with-node (instalar también Node.js)
#            --prefix DIR   --local (compilar el código que está junto a este script, sin clonar)   --no-launch   -h
set -uo pipefail

REPO_URL="${SYNAPSEBOX_REPO:-https://github.com/OctavioproYT452/SynapseBox.git}"
SUBDIR="APPS/Linux"
PREFIX="$HOME/.local"; YES=0; SERVICE=0; NODE=0; LOCAL=0; LAUNCH=1
while [ $# -gt 0 ]; do
  case "$1" in
    -y|--yes) YES=1 ;; --service) SERVICE=1 ;; --with-node) NODE=1 ;; --local) LOCAL=1 ;; --no-launch) LAUNCH=0 ;;
    --prefix) PREFIX="${2:?falta el directorio}"; shift ;;
    -h|--help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Opción desconocida: $1"; exit 1 ;;
  esac; shift
done

# ---------- aspecto (mismos colores que la app de Android) ----------
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
  A=$'\e[38;2;109;124;255m'; D=$'\e[38;2;63;77;209m'; G=$'\e[38;2;46;160;100m'; Y=$'\e[38;2;214;140;20m'; R=$'\e[38;2;210;70;70m'; W=$'\e[1;97m'; M=$'\e[38;2;141;154;179m'; Z=$'\e[0m'
else A=""; D=""; G=""; Y=""; R=""; W=""; M=""; Z=""; fi
STEPS=6; N=0
banner() {
  echo
  echo "${A}  ╭────────────────────────────────────────────╮${Z}"
  echo "${A}  │${Z}  ${W}SynapseBox${Z} ${M}· instalador para Linux${Z}            ${A}│${Z}"
  echo "${A}  │${Z}  ${M}Tu nube, en tu propio servidor${Z}                ${A}│${Z}"
  echo "${A}  ╰────────────────────────────────────────────╯${Z}"
  echo
}
step() { N=$((N+1)); echo; echo "${A}▌${Z} ${W}[$N/$STEPS] $*${Z}"; }
ok()   { echo "  ${G}✔${Z} $*"; }
info() { echo "  ${M}$*${Z}"; }
warn() { echo "  ${Y}!${Z} $*"; }
die()  { echo; echo "  ${R}✘ $*${Z}"; echo "  ${M}Si necesitas ayuda, copia este mensaje y el error de arriba.${Z}"; exit 1; }
ask() { # ask "pregunta" defecto(s/n) → 0 si sí
  [ "$YES" -eq 1 ] && { [ "$2" = s ]; return; }
  [ -r /dev/tty ] || { [ "$2" = s ]; return; }
  local h="[S/n]"; [ "$2" = n ] && h="[s/N]"; local a
  printf "  %s%s%s %s " "$W" "$1" "$Z" "$h" >/dev/tty; read -r a </dev/tty || a=""
  case "${a:-$2}" in s|S|si|SI|Sí|y|Y) return 0 ;; *) return 1 ;; esac
}
has() { command -v "$1" >/dev/null 2>&1; }

banner
[ "$(id -u)" -eq 0 ] && warn "Estás ejecutando como root: la app se instalará para root. Es mejor ejecutarlo con tu usuario normal."

# ---------- 1. sistema ----------
step "Detectando tu sistema"
. /etc/os-release 2>/dev/null || true
IDS=" ${ID:-} ${ID_LIKE:-} "; PM=""
case "$IDS" in
  *" debian "*|*" ubuntu "*|*" linuxmint "*|*" pop "*) PM=apt ;;
  *" fedora "*|*" rhel "*|*" centos "*|*" rocky "*|*" almalinux "*) PM=dnf ;;
  *" arch "*|*" manjaro "*|*" endeavouros "*) PM=pacman ;;
  *" suse "*|*" opensuse"*|*" sles "*) PM=zypper ;;
  *" alpine "*) PM=apk ;;
  *" void "*) PM=xbps ;;
esac
if [ -z "$PM" ]; then for p in apt-get dnf pacman zypper apk xbps-install; do has "$p" && { PM="${p/apt-get/apt}"; PM="${PM/xbps-install/xbps}"; break; }; done; fi
ok "${PRETTY_NAME:-Linux} · $(uname -m) · gestor de paquetes: ${PM:-desconocido}"
has curl || has wget || true
{ has curl && curl -fsI --max-time 15 https://github.com >/dev/null 2>&1; } || { has git && git ls-remote --exit-code "$REPO_URL" HEAD >/dev/null 2>&1; } || warn "No pude comprobar la conexión con GitHub; si falla más adelante, revisa tu internet."

# ---------- 2. paquetes ----------
step "Instalando lo necesario"
case "$PM" in
  apt)    PKGS="build-essential pkg-config libgtk-4-dev git curl ca-certificates"; NODEPKG="nodejs npm" ;;
  dnf)    PKGS="gcc gcc-c++ make pkgconf-pkg-config gtk4-devel git curl ca-certificates"; NODEPKG="nodejs npm" ;;
  pacman) PKGS="base-devel gtk4 git curl ca-certificates"; NODEPKG="nodejs npm" ;;
  zypper) PKGS="gcc gcc-c++ make pkg-config gtk4-devel git curl ca-certificates"; NODEPKG="nodejs npm" ;;
  apk)    PKGS="build-base pkgconf gtk4.0-dev git curl ca-certificates"; NODEPKG="nodejs npm" ;;
  xbps)   PKGS="base-devel pkg-config gtk4-devel git curl ca-certificates"; NODEPKG="nodejs" ;;
  *)      PKGS=""; NODEPKG="" ;;
esac
MISSING=()
has git || MISSING+=("git"); has curl || MISSING+=("curl"); { has cc || has gcc; } || MISSING+=("compilador C")
has pkg-config || MISSING+=("pkg-config"); pkg-config --exists gtk4 2>/dev/null || MISSING+=("GTK 4 (desarrollo)")
if [ "$NODE" -eq 0 ] && ! has node && [ -n "$NODEPKG" ]; then ask "¿Instalar también Node.js (para alojar el servidor SynapseBox en este equipo)?" n && NODE=1; fi
if [ "$NODE" -eq 1 ] && ! has node; then MISSING+=("Node.js"); fi
if [ ${#MISSING[@]} -eq 0 ]; then
  ok "Ya tienes todo lo necesario instalado"
else
  info "Falta: ${MISSING[*]}"
  [ -n "$PM" ] || die "No reconozco tu gestor de paquetes. Instala a mano: compilador C, pkg-config, GTK 4 (archivos de desarrollo), git y curl; luego vuelve a ejecutar este instalador."
  ALL="$PKGS"; [ "$NODE" -eq 1 ] && ALL="$ALL $NODEPKG"
  SUDO=""
  if [ "$(id -u)" -ne 0 ]; then
    if has sudo; then SUDO="sudo"; elif has doas; then SUDO="doas"; else die "Hace falta sudo para instalar paquetes y no lo encuentro. Ejecuta como root: su -c 'bash $0'"; fi
    info "Se necesitan permisos de administrador para instalar paquetes: $SUDO te pedirá tu contraseña."
    [ "$SUDO" = sudo ] && { sudo -v || die "No se pudo obtener permiso de administrador."; }
  fi
  case "$PM" in
    apt)    $SUDO apt-get update && $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y $ALL ;;
    dnf)    $SUDO dnf install -y $ALL ;;
    pacman) $SUDO pacman -S --needed --noconfirm $ALL ;;
    zypper) $SUDO zypper --non-interactive install $ALL ;;
    apk)    $SUDO apk add $ALL ;;
    xbps)   $SUDO xbps-install -Sy $ALL ;;
  esac || die "No se pudieron instalar los paquetes ($ALL)."
  ok "Paquetes instalados"
fi

# ---------- 3. Rust ----------
step "Comprobando Rust"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
rust_ok() { has cargo && [ "$(printf '%s\n1.80.0\n' "$(cargo --version | awk '{print $2}')" | sort -V | head -1)" = "1.80.0" ]; }
if rust_ok; then ok "$(cargo --version)"; else
  info "Instalando Rust con rustup (solo para tu usuario, sin sudo)…"
  has curl || die "Falta curl."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal || die "No se pudo instalar Rust."
  . "$HOME/.cargo/env"; rust_ok || die "Rust quedó instalado pero es demasiado antiguo (se necesita 1.80 o superior)."
  ok "$(cargo --version)"
fi

# ---------- 4. código ----------
step "Descargando SynapseBox"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/synapsebox-install.XXXXXX")"; trap 'rm -rf "$WORK"' EXIT
SRC=""
if [ "$LOCAL" -eq 1 ]; then
  SRC="$(cd "$(dirname "$0")" && pwd)"; ok "Usando el código local: $SRC"
else
  has git || die "Falta git."
  git clone --depth 1 --filter=blob:none --sparse "$REPO_URL" "$WORK/repo" 2>&1 | sed "s/^/  ${M}/;s/$/${Z}/" ; [ -d "$WORK/repo/.git" ] || die "No se pudo clonar $REPO_URL"
  git -C "$WORK/repo" sparse-checkout set "$SUBDIR" >/dev/null 2>&1 || die "No se pudo preparar la carpeta $SUBDIR"
  ok "Repositorio clonado"
  L="$WORK/repo/$SUBDIR"
  if [ -f "$L/Cargo.toml" ] && [ -f "$L/install.sh" ]; then SRC="$L"
  else
    T="$(ls "$L"/dist/SynapseBox-v*.tar.gz 2>/dev/null | sort -V | tail -1)"
    [ -n "$T" ] || die "No encontré el código de la app en $SUBDIR (ni un paquete SynapseBox-vX.Y.Z.tar.gz en $SUBDIR/dist)."
    mkdir -p "$WORK/src" && tar -xzf "$T" -C "$WORK/src" || die "No se pudo descomprimir $T"
    SRC="$(dirname "$(find "$WORK/src" -maxdepth 2 -name install.sh | head -1)")"
    ok "Versión encontrada: $(basename "$T")"
  fi
fi
[ -f "$SRC/install.sh" ] || die "El código descargado no contiene install.sh"

# ---------- 5. compilar e instalar ----------
step "Compilando e instalando (la primera vez tarda unos minutos)"
info "Se optimiza para el procesador de este equipo. Destino: $PREFIX"
EXTRA=(); [ "$SERVICE" -eq 1 ] && EXTRA+=(--service)
( cd "$SRC" && bash install.sh --prefix "$PREFIX" "${EXTRA[@]}" ) || die "La compilación o la instalación falló."
ok "SynapseBox instalado en $PREFIX/bin"

# ---------- 6. final ----------
step "Últimos ajustes"
case ":$PATH:" in
  *":$PREFIX/bin:"*) ok "«sbox» ya está en tu PATH" ;;
  *)
    LINE="export PATH=\"$PREFIX/bin:\$PATH\"  # SynapseBox"
    for f in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.zshrc"; do [ -f "$f" ] && ! grep -q "# SynapseBox" "$f" 2>/dev/null && echo "$LINE" >> "$f"; done
    ok "Añadí $PREFIX/bin a tu PATH (abre una terminal nueva para usar «sbox»)" ;;
esac
echo
echo "${A}  ╭────────────────────────────────────────────╮${Z}"
echo "${A}  │${Z}  ${G}✔ Listo${Z}: busca ${W}SynapseBox${Z} en tu menú de apps  ${A}│${Z}"
echo "${A}  │${Z}  ${M}o escribe en la terminal:${Z}  ${W}sbox help${Z}          ${A}│${Z}"
echo "${A}  ╰────────────────────────────────────────────╯${Z}"
echo
if [ "$LAUNCH" -eq 1 ] && { [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; } && ask "¿Abrir SynapseBox ahora?" s; then
  nohup "$PREFIX/bin/synapsebox-linux" >/dev/null 2>&1 & disown 2>/dev/null || true
fi
exit 0
