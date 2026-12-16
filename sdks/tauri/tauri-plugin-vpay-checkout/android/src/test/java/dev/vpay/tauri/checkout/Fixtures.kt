package dev.vpay.tauri.checkout

import java.io.File
import org.json.JSONObject

/** The pages as the Rust core emits them: `core/tests/screens/<name>.json`, kept in step by the core's own test. */
internal object Fixtures {
  val names: List<String> =
    File(System.getProperty("vpay.screens.dir")!!)
      .listFiles { f -> f.extension == "json" }!!
      .map { it.nameWithoutExtension }
      .sorted()

  fun json(name: String): JSONObject =
    JSONObject(File(System.getProperty("vpay.screens.dir")!!, "$name.json").readText())

  fun view(name: String): SheetView = parseView(json(name)) ?: error("$name does not parse")
}
