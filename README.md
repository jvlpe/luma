# Luma

Control de brillo físico DDC/CI para Windows x64, escrito en Rust con Win32. Sin instalador, conexión a Internet, servicios ni telemetría.

## Uso

- Abre Luma desde el sol amarillo de la bandeja. Si el panel está abierto, Esc o un clic fuera lo ocultan.
- Arrastra la barra superior para igualar todas las pantallas compatibles. Cuando sus valores difieren, la barra muestra la media aproximada. Las demás barras actúan por separado.
- Usa la rueda sobre una barra para ajustar en pasos de 5 puntos. Las flechas ajustan el conjunto.
- Cambia noche, normal y dia en config.toml junto al ejecutable. Usa enteros de 0 a 100. Vuelve a abrir el panel para recargar. Al iniciar se lee el brillo actual sin aplicar ningún perfil.
- El botón de actualizar vuelve a detectar los monitores. Si una pantalla no responde, comprueba DDC/CI en su menú físico. Clic derecho en el sol para salir.

## Portabilidad

La carpeta portable puede contener Luma.exe y config.toml. Se puede ejecutar el EXE solo con los valores predeterminados 10, 30 y 80. El acceso directo Luma.lnk de shell:startup ejecuta Luma.exe --tray al iniciar sesión. Si mueves el programa, actualiza el destino y el directorio de trabajo. Para quitar el inicio automático, elimina ese acceso directo. Para retirar el programa, sal desde la bandeja y borra la carpeta portable.

--show abre el panel. --probe seguido de la ruta a un archivo nuevo guarda un diagnóstico de solo lectura de los monitores.

## Desarrollo

Desde PowerShell en este directorio, ejecuta .\compilar.ps1 en una sesión nueva. Usa la cadena local .toolchain con Rust, el destino x86_64-pc-windows-gnullvm y LLVM-MinGW. Las dependencias se resuelven desde la caché local con Cargo.lock. El script compila el icono, ejecuta pruebas unitarias y genera target\x86_64-pc-windows-gnullvm\release\luma.exe. No sustituye el ejecutable en uso. La prueba de hardware four_monitors está excluida por defecto y requiere cuatro pantallas al 30 %.

Para actualizar, sal desde el icono y sustituye únicamente Luma.exe. El proyecto y sus herramientas se pueden conservar por separado.
