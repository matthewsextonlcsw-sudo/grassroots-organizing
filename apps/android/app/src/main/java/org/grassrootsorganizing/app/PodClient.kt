package org.grassrootsorganizing.app

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.OutputStreamWriter
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID

data class AndroidPodSummary(
    val orgName: String,
    val place: String,
    val zkMode: Boolean,
    val orgPk: String?,
    val anonymousMode: Boolean,
    val youthMode: Boolean
)

object PodClient {
    suspend fun fetchState(baseUrl: String, sessionToken: String?): Result<AndroidPodSummary> =
        withContext(Dispatchers.IO) {
            runCatching {
                val conn = (URL(baseUrl.trimEnd('/') + "/api/state").openConnection() as HttpURLConnection).apply {
                    requestMethod = "GET"
                    connectTimeout = 8000
                    readTimeout = 8000
                    setRequestProperty("Accept", "application/json")
                    if (!sessionToken.isNullOrBlank()) {
                        setRequestProperty("Cookie", "pod_session=$sessionToken")
                    }
                }
                val code = conn.responseCode
                val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
                    ?.bufferedReader()?.readText().orEmpty()
                if (code !in 200..299) error("HTTP $code: $text")
                val json = JSONObject(text)
                val pack = json.getJSONObject("pack")
                val zk = json.optJSONObject("zk")
                AndroidPodSummary(
                    orgName = pack.optString("name", "Grassroots Pod"),
                    place = pack.optString("place", ""),
                    zkMode = zk?.optBoolean("zk_mode", false) ?: false,
                    orgPk = zk?.optString("org_pk", "")?.takeIf { it.isNotBlank() },
                    anonymousMode = pack.optBoolean("anonymous_mode", false),
                    youthMode = pack.optBoolean("youth_mode", false)
                )
            }
        }

    suspend fun checkIn(
        baseUrl: String,
        sessionToken: String?,
        handle: String,
        contact: String,
        district: String,
        stance: String,
        orgPk: String?
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val personId = UUID.randomUUID().toString()
            val payload = JSONObject()
            if (!orgPk.isNullOrBlank()) {
                val inner = JSONObject().apply {
                    put("handle", handle)
                    put("contact", contact)
                    put("district", district)
                    put("role_tag", "volunteer")
                    put("stance", stance)
                }.toString()
                val env = RustBridge.zkSeal(orgPk, "people.zk|$personId", inner)
                    ?: error("ZK sealing failed")
                payload.put("person_id", personId)
                payload.put("handle", "")
                payload.put("contact", "")
                payload.put("district", "")
                payload.put("role_tag", "volunteer")
                payload.put("stance", stance)
                payload.put("zk_envelope", env)
            } else {
                payload.put("handle", handle)
                payload.put("contact", contact)
                payload.put("district", district)
                payload.put("role_tag", "volunteer")
                payload.put("stance", stance)
            }
            val conn = (URL(baseUrl.trimEnd('/') + "/api/checkin").openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                connectTimeout = 8000
                readTimeout = 8000
                doOutput = true
                setRequestProperty("Content-Type", "application/json")
                if (!sessionToken.isNullOrBlank()) {
                    setRequestProperty("Cookie", "pod_session=$sessionToken")
                }
            }
            OutputStreamWriter(conn.outputStream).use { it.write(payload.toString()) }
            val code = conn.responseCode
            val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
                ?.bufferedReader()?.readText().orEmpty()
            if (code !in 200..299) error("HTTP $code: $text")
            JSONObject(text).optString("handle", "Checked In")
        }
    }
}
