<h1 align="center">☀️ Luma</h1>

<p align="center"><strong>Control de brillo para varios monitores desde la bandeja de Windows.</strong></p>

<p align="center">
  <a href="https://github.com/jvlpe/luma/releases/latest/download/Luma.exe">Descargar Luma.exe</a> ·
  <a href="#compilar-en-windows">Compilar</a> ·
  <a href="#uso">Uso</a> ·
  <a href="#archivos-y-configuración">Configuración</a>
</p>

<p align="center">
  <img src="docs/panel.png" width="364" alt="Panel compacto de Luma con el control de brillo general y tres presets">
</p>

Hice Luma en una tarde con ayuda de IA. Quería cambiar el brillo de mis cuatro pantallas con un solo gesto y tener el control de cada una cerca cuando lo necesitara. El resultado es una aplicación portable para Windows x64, escrita en Rust con Win32, que controla el brillo físico mediante DDC/CI y funciona sin conexión.

## Capturas

| Controles por pantalla | Calendario semanal |
| :---: | :---: |
| <img src="docs/pantallas.png" width="320" alt="Luma con cuatro monitores y un deslizador independiente para cada uno"> | <img src="docs/calendario.png" width="320" alt="Calendario de Luma con los días de la semana, los modos Día y Noche y la duración de la transición"> |

## Uso

| Acción | Cómo hacerlo |
| --- | --- |
| Cambiar el brillo de todo el conjunto | Gira la rueda sobre el sol de la bandeja o arrastra el deslizador superior. La rueda cambia el brillo en pasos de 5 puntos. |
| Ajustar un solo monitor | Abre **Pantallas** y usa el deslizador de ese monitor. La barra superior muestra la media aproximada cuando los niveles difieren. |
| Guardar y aplicar un preset | Haz clic derecho en **P1**, **P2** o **P3** para guardar el nivel de cada monitor. Haz clic izquierdo en ese mismo botón para recuperarlo. |
| Automatizar el brillo | Abre **Calendario**, elige los días y configura la hora y el porcentaje de **Día** y **Noche**. Enciende el interruptor para activar el horario. |
| Detectar de nuevo los monitores | Usa el botón de actualizar del panel o **Detectar pantallas** en el menú del icono. |

Abre el panel desde el icono del sol. Pulsa **Esc** o haz clic fuera para ocultarlo. Para cerrar la aplicación, haz clic derecho en el icono y elige **Salir**.

El calendario usa la hora local y empieza cada transición a la hora indicada. Elige **Inmediata** para aplicar el brillo de golpe. Si cambias el brillo a mano durante una transición, Luma la cancela. Los cambios programados que se pierden con el equipo apagado no se recuperan al iniciar.

### Monitores compatibles

El monitor debe admitir **DDC/CI** para que Luma pueda leer y cambiar su brillo. Si una pantalla no responde, comprueba que DDC/CI está activado en el menú físico del monitor y vuelve a detectar las pantallas. Los adaptadores y bases pueden afectar a la comunicación. Si usas uno, prueba una conexión directa.

## Compilar en Windows

Puedes descargar el ejecutable portable desde la [última release](https://github.com/jvlpe/luma/releases/latest) o generar tu propio `luma.exe` para Windows x64 con estos pasos.

1. Clona el repositorio y entra en su carpeta.

   ```powershell
   git clone https://github.com/jvlpe/luma.git
   cd luma
   New-Item -ItemType Directory -Force .toolchain | Out-Null
   ```

2. Descarga Rustup para Windows x64 y guárdalo como `.toolchain/rustup-init.exe`. [Descargar Rustup](https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe)
3. Descarga el ZIP de **LLVM-MinGW UCRT para Windows x86_64**. Extrae su carpeta y ponla en `.toolchain/mingw64`. Comprueba que `bin/x86_64-w64-mingw32-clang.exe` queda directamente dentro de esa carpeta. [Descargar LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw/releases)
4. Ejecuta estos comandos desde la raíz del proyecto. Rustup y Cargo se guardarán dentro de `.toolchain`.

   ```powershell
   $env:RUSTUP_HOME = "$PWD\.toolchain\rustup"
   $env:CARGO_HOME = "$PWD\.toolchain\cargo"

   .\.toolchain\rustup-init.exe -y --no-modify-path --default-host x86_64-pc-windows-gnu --default-toolchain stable --profile minimal

   $target = "x86_64-pc-windows-gnullvm"
   & "$env:CARGO_HOME\bin\rustup.exe" target add $target
   & "$env:CARGO_HOME\bin\cargo.exe" fetch --locked --target $target

   powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\compilar.ps1
   ```

   El script compila el icono, ejecuta las pruebas unitarias y genera `target/x86_64-pc-windows-gnullvm/release/luma.exe`. La prueba que requiere cuatro monitores físicos se omite en la ejecución habitual.

5. Copia `luma.exe` a una carpeta en la que puedas escribir y ábrelo. Aparecerá el sol en la bandeja de Windows.

## Archivos y configuración

Luma guarda sus ajustes junto al ejecutable. Puedes llevarte toda la carpeta a otro equipo.

| Archivo | Contenido |
| --- | --- |
| `config.toml` | Opcional. Define los valores iniciales de P1, P2 y P3 mientras esos botones no tengan un preset guardado. |
| `preset-1.txt`, `preset-2.txt`, `preset-3.txt` | Niveles por monitor. Cada archivo se crea cuando guardas el preset correspondiente. |
| `horario.txt` | Programación semanal. Se crea cuando editas el calendario. |

Si quieres definir tus propios valores iniciales, crea `config.toml` junto a `luma.exe`. El orden de P1, P2 y P3 es `noche`, `normal` y `dia`.

```toml
noche = 10
normal = 30
dia = 80
```

### Iniciar con Windows

Pulsa **Win + R**, escribe `shell:startup` y crea en esa carpeta un acceso directo a `luma.exe` con el argumento `--tray`. Borra el acceso directo si quieres desactivar el inicio automático.

`--show` abre el panel al iniciar. Desde la carpeta del ejecutable, `.\luma.exe --probe .\monitores.txt` guarda un diagnóstico de solo lectura. Usa un nombre de salida nuevo.

## Código y licencia

`src/main.rs` contiene la interfaz Win32 y la bandeja. `src/display.rs` se encarga de detectar los monitores y comunicarse con ellos. `src/calendar.rs` gestiona el horario y las transiciones.

Licencia [MIT](LICENSE).
