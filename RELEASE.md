# Versión 2.29.0

- **Enlaces compartidos con límite de descargas:** `max_downloads` al crear el enlace y contador de descargas; al llegar al tope responde 410. Nueva API `POST /api/share/update` (caducidad, límite, contraseña, reiniciar contador).
- **`GET /api/shares` más seguro y útil:** ya no devuelve el hash de la contraseña; añade `url`, `locked`, `expired`, `max_dl` y `dl_count`.
- **Notas rápidas en el servidor:** API `/api/notes` (crear, listar con búsqueda, editar, fijar y borrar).
- **Historial de accesos:** `GET /api/security/logins` con los inicios de sesión correctos y fallidos de cada usuario (180 días).
- **API para apps:** `api` sube a 5 y `/api/client/info` anuncia `notes`, `logins` y `share-limits`.
- **README:** sección «Enlaces con límite, notas e historial de accesos» y las APIs nuevas en la tabla.
