# Versión 2.31.0

- **Editor de documentos rediseñado al estilo Office:** cinta de opciones con pestañas, barra de estado y un color propio para cada tipo (azul texto, verde hoja, naranja presentación).
- **Texto (Word):** página A4 sobre fondo gris, fuente y tamaño en pt, estilos de título, subíndices, resaltado, tablas, imágenes, saltos de página, símbolos, zoom y contador de palabras.
- **Hoja de cálculo (Excel):** cuadrícula fluida con una sola celda editable a la vez (ya no hay un campo por celda), cabeceras de filas y columnas, barra de fórmulas, selección de rangos, copiar y pegar con tabuladores, deshacer y rehacer, negrita, cursiva, subrayado, alineación, color de fuente y relleno, Autosuma, insertar y borrar filas y columnas, ordenar y estadísticas de la selección. 60 filas × 26 columnas.
- **Presentación (PowerPoint):** miniaturas, edición directa sobre la diapositiva, **10 diseños predeterminados**, 4 disposiciones (portada, contenido, dos columnas y sección) y modo presentación a pantalla completa. Los diseños y los estilos de celda se aplican también al exportar con LibreOffice.
- **API:** `GET /api/office/status` devuelve ahora `themes` y `layouts`; las hojas guardan `styles` por celda (se siguen leyendo las antiguas con `bold`) y las presentaciones `theme` y, por diapositiva, `layout`, `title`, `body` y `body2`.
- **README:** descripción actualizada del editor.
