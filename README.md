# Luma

Hice Luma en una tarde con ayuda de IA. Quería ajustar el brillo de todos mis monitores desde la bandeja de Windows con una aplicación ligera y portable.

Luma controla el brillo físico por DDC/CI. Está escrita en Rust con Win32 y funciona sin conexión.

## Uso

- Abre Luma desde el sol amarillo de la bandeja. Si el panel está abierto, Esc o un clic fuera lo ocultan.
- Arrastra la barra superior para igualar todas las pantallas compatibles. Cuando sus valores difieren, la barra muestra la media aproximada. Las demás barras actúan por separado.
- Usa la rueda sobre una barra para ajustar en pasos de 5 puntos. Las flechas ajustan el conjunto.
- Gira la rueda encima del sol de la bandeja para ajustar el brillo general de 5 en 5. El control de rueda de la bandeja se registra al pasar sobre el icono y se retira al salir. No recoge pulsaciones del teclado.
- P1, P2 y P3 guardan combinaciones independientes. Ajusta las pantallas y haz clic derecho en el botón que quieras sobrescribir. El clic izquierdo recupera los niveles de las pantallas coincidentes. Los archivos preset-1.txt, preset-2.txt y preset-3.txt se crean al guardar junto al EXE. Antes de guardar se usan los porcentajes de config.toml en orden noche, normal, dia.
- El botón de actualizar vuelve a detectar los monitores. Si una pantalla no responde, comprueba DDC/CI en su menú físico. Clic derecho en el sol para salir.

## Panel y calendario semanal

Pulsa Pantallas para desplegar las barras individuales. Pulsa Calendario para editar la programación y usa su interruptor para activarla o ponerla en pausa. Marca los días deseados. Día y Noche tienen casillas, brillo y hora independientes de los presets manuales. Usa los botones o la rueda sobre cada valor. El porcentaje cambia en pasos de 5 y la hora en pasos de 15 minutos.

La transición empieza a la hora local elegida y lleva cada monitor desde su nivel hasta el objetivo durante el tiempo indicado. Elige Inmediata para omitir la transición. Un ajuste manual o una modificación del horario cancela la transición en curso. No se recuperan eventos perdidos con el equipo apagado. El archivo horario.txt se guarda al editar y admite la lectura de la versión anterior ignorando el antiguo modo intermedio.

## Portabilidad

Guarda Luma.exe en una carpeta de tu elección. Para personalizar los valores iniciales, crea config.toml junto al ejecutable. Se puede ejecutar el EXE solo con los valores predeterminados 10, 30 y 80. Para iniciar Luma con Windows, abre `shell:startup` y crea allí un acceso directo a `Luma.exe --tray`. Si mueves el programa, actualiza el destino y el directorio de trabajo. Para quitar el inicio automático, elimina ese acceso directo. Para retirar el programa, sal desde la bandeja y borra la carpeta portable.

--show abre el panel. --probe seguido de la ruta a un archivo nuevo guarda un diagnóstico de solo lectura de los monitores.

## Compilar

En Windows x64, prepara Rust mediante Rustup y LLVM-MinGW. El script usa Rustup y Cargo en `.toolchain/cargo/bin`, su directorio de toolchains en `.toolchain/rustup` y los binarios de LLVM-MinGW en `.toolchain/mingw64/bin`.

Con esas rutas preparadas, ejecuta desde la raíz en PowerShell para instalar el destino y descargar las dependencias iniciales:

```powershell
$env:RUSTUP_HOME = "$PWD\.toolchain\rustup"
$env:CARGO_HOME = "$PWD\.toolchain\cargo"
& "$env:CARGO_HOME\bin\rustup.exe" default stable
& "$env:CARGO_HOME\bin\rustup.exe" target add x86_64-pc-windows-gnullvm
& "$env:CARGO_HOME\bin\cargo.exe" fetch --locked --target x86_64-pc-windows-gnullvm
.\compilar.ps1
```

El script genera el icono, ejecuta las pruebas unitarias y deja el ejecutable en `target/x86_64-pc-windows-gnullvm/release/luma.exe`. La prueba manual de los cuatro monitores queda fuera de la ejecución habitual.
