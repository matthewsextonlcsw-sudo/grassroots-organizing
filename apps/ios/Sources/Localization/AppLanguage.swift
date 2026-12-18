import Foundation

enum AppLanguage: String, CaseIterable, Identifiable, Sendable {
    case en
    case es

    var id: String { rawValue }

    var shortLabel: String {
        switch self {
        case .en: return "EN"
        case .es: return "ES"
        }
    }

    var toggleNext: AppLanguage {
        self == .en ? .es : .en
    }

    static var systemDefault: AppLanguage {
        if Locale.preferredLanguages.first?.hasPrefix("es") == true {
            return .es
        }
        return .en
    }
}

enum L10n {
    static func t(_ key: String, lang: AppLanguage) -> String {
        let pair = table[key]
        switch lang {
        case .en: return pair?.0 ?? key
        case .es: return pair?.1 ?? key
        }
    }

    private static let table: [String: (String, String)] = [
        // Tabs
        "tab_home": ("Home", "Inicio"),
        "tab_checkin": ("Check-In", "Registro"),
        "tab_map": ("Map", "Mapa"),
        "tab_speak": ("Speak", "Hablar"),
        "tab_vault": ("Vault", "Bóveda"),

        // Home / Dashboard
        "connecting": ("Connecting to Pod...", "Conectando al Pod..."),
        "zero_pii_badge": ("Zero-PII / Youth-Safe", "Cero Datos / Seguro para Jóvenes"),
        "sign_in_invite": ("Sign In with Invite", "Entrar con Invitación"),
        "scan_qr": ("Scan QR", "Escanear QR"),
        "sign_out": ("Sign Out", "Cerrar Sesión"),
        "pod_url": ("Pod URL", "URL del Pod"),
        "active_campaigns": ("Active Campaigns", "Campañas Activas"),
        "no_campaigns": ("No active campaigns loaded.", "No hay campañas activas cargadas."),
        "mobius_loops": ("Mobius Loops", "Ciclos Mobius"),
        "field_alerts": ("Field & Safety Alerts", "Alertas de Campo y Seguridad"),
        "no_alerts": ("No active field alerts.", "No hay alertas de campo activas."),
        "offline_helper_section": ("Optional On-Device Helper", "Asistente Opcional en el Dispositivo"),
        "offline_helper_toggle": ("Offline AI Coach (Off by Default)", "Asistente IA Sin Red (Apagado por Defecto)"),
        "offline_helper_note": ("Stays 100% off unless turned on. Zero cloud tracking or third-party AI telemetry.", "Permanece 100% apagado si no lo activas. Cero rastreo ni IA en la nube."),
        "offline_banner_title": ("Offline Mode Active", "Modo Sin Conexión Activo"),
        "queued_count": ("Queued encrypted check-ins", "Registros cifrados en espera"),
        "sync_now": ("Sync Now", "Sincronizar Ahora"),
        "privacy_account_section": ("Privacy & Account", "Privacidad y Cuenta"),
        "delete_account_btn": ("Delete My Account & Local Data", "Borrar Mi Cuenta y Datos Locales"),
        "delete_account_title": ("Delete Account & Wipe Data?", "¿Borrar Cuenta y Datos?"),
        "delete_account_msg": ("This removes your member record from the pod and wipes all local keys, tokens, and drafts on this phone.", "Esto elimina tu registro del pod y borra todas las llaves, sesiones y borradores de este teléfono."),
        "delete_confirm": ("Delete Everything", "Borrar Todo"),
        "cancel": ("Cancel", "Cancelar"),
        "target_prefix": ("Target", "Objetivo"),

        // Invite & Pod URL sheets
        "invite_code": ("Invite Code", "Código de Invitación"),
        "paste_invite": ("Paste invite token", "Pega el token de invitación"),
        "display_handle": ("Display Handle", "Nombre o Seudónimo"),
        "codename_placeholder": ("Codename or name", "Seudónimo o nombre"),
        "new_codename": ("New Anonymous Codename", "Nuevo Seudónimo Anónimo"),
        "district_placeholder": ("Neighborhood / District", "Barrio / Distrito"),
        "redeem_title": ("Redeem Invite", "Canjear Invitación"),
        "join_btn": ("Join", "Unirse"),
        "pod_conn_title": ("Pod Connection", "Conexión al Pod"),
        "use_local_sim": ("Use Local Simulator Server (127.0.0.1:8790)", "Usar Servidor Local (127.0.0.1:8790)"),
        "save": ("Save", "Guardar"),

        // QR Scanner
        "qr_title": ("Scan Flyer or Invite QR", "Escanear QR del Volante o Invitación"),
        "qr_sim_note": ("Camera preview runs on a physical iPhone. Paste or test a QR code below:", "La cámara funciona en un iPhone físico. Pega o prueba un código QR aquí:"),
        "qr_paste_label": ("QR payload or invite link", "Texto QR o enlace de invitación"),
        "qr_apply": ("Use Code", "Usar Código"),

        // Check-In
        "zero_pii_checkin": ("Zero-PII Volunteer Check-In", "Registro de Voluntarios Sin Datos"),
        "codename_label": ("Codename", "Seudónimo"),
        "optional_contact": ("Optional contact (leave blank in anonymous mode)", "Contacto opcional (deja vacío en modo anónimo)"),
        "anon_contact_disabled": ("Anonymous / Youth-Safe Mode: contacts disabled", "Modo Anónimo / Juvenil: contactos desactivados"),
        "stance": ("Stance", "Postura"),
        "stance_with_us": ("With Us", "Con Nosotros"),
        "stance_fence": ("On the Fence", "Indeciso"),
        "stance_hard_no": ("Hard No", "No Rotundo"),
        "role": ("Role", "Rol"),
        "role_volunteer": ("Volunteer", "Voluntario"),
        "role_canvasser": ("Canvasser", "Brigadista"),
        "role_speaker": ("Speaker", "Orador"),
        "role_youth": ("Youth Ally", "Aliado Juvenil"),
        "submit_checkin": ("Submit Check-In", "Enviar Registro"),
        "pulse_section": ("Workload & Readiness Pulse (Ring 2+)", "Pulso de Carga y Preparación (Anillo 2+)"),
        "workload": ("Workload", "Carga"),
        "readiness": ("Readiness", "Preparación"),
        "rest_switch": ("Rest Switch (step back today)", "Modo Descanso (pausa por hoy)"),
        "need_backup": ("Need Backup", "Necesito Apoyo"),
        "send_pulse": ("Send Operational Pulse", "Enviar Pulso Operativo"),
        "pulse_ring_hint": ("Sign in with a Ring 2+ invite on Home to submit operational pulses.", "Entra con una invitación Anillo 2+ en Inicio para enviar tu pulso."),
        "saved_offline_msg": ("Saved offline (encrypted). Will sync automatically when signal returns.", "Guardado sin conexión (cifrado). Se enviará al volver la señal."),

        // Walk Map
        "map_signin_req": ("Sign in with a Ring 2+ invite to load field walk routes.", "Entra con una invitación Anillo 2+ para ver las rutas."),
        "no_routes": ("No walk routes assigned yet.", "Aún no hay rutas asignadas."),
        "locate_me": ("My GPS", "Mi GPS"),
        "walk_stops": ("Stops", "Paradas"),
        "update_stop_stance": ("Update Stop Stance", "Actualizar Postura de Parada"),

        // Speak / Testimony
        "timer_section": ("3-Minute Public Hearing Timer", "Temporizador de Audiencia (3 Min)"),
        "start": ("Start", "Iniciar"),
        "pause": ("Pause", "Pausar"),
        "reset": ("Reset", "Reiniciar"),
        "remind_hearing": ("Remind Me in 1 Hour", "Recordarme en 1 Hora"),
        "reminder_scheduled": ("Local hearing reminder set for 1 hour.", "Recordatorio local programado en 1 hora."),
        "talking_points": ("Talking Points (501(c)(3) Guardrail)", "Puntos Clave (Regla 501(c)(3))"),
        "c3_safe": ("Nonpartisan policy focus — safe for 501(c)(3).", "Enfoque de política no partidista — seguro para 501(c)(3)."),
        "c3_warn": ("Electioneering words detected (e.g. elect/vote for candidate). Keep 501(c)(3) remarks on policy.", "Palabras electorales detectadas. Mantén los comentarios 501(c)(3) sobre políticas públicas."),
        "save_draft": ("Save Encrypted Draft", "Guardar Borrador Cifrado"),
        "log_testimony": ("Log Testimony", "Registrar Testimonio"),
        "draft_saved": ("Saved locally with XChaCha20-Poly1305.", "Guardado localmente con XChaCha20-Poly1305."),
        "draft_loaded": ("Decrypted saved draft from device vault.", "Borrador descifrado de la bóveda del dispositivo."),

        // Ring 3 Vault
        "ring3_req_title": ("Ring 3 Core Access Required", "Se Requiere Acceso Anillo 3"),
        "ring3_req_desc": ("Sign in with a Ring 3 or Ring 4 invite on the Home tab to unlock Hold-to-View Canary briefs.", "Entra con una invitación Anillo 3 o 4 en Inicio para ver los informes protegidos."),
        "unlock_vault": ("Unlock Ring 3 Vault", "Desbloquear Bóveda Anillo 3"),
        "unlock_desc": ("Briefs are blurred until you press and hold, watermarked to your handle, and blacked out during screen recording.", "Los informes se ven borrosos hasta mantener presionado, llevan marca de agua y se ocultan si grabas pantalla."),
        "unlock_btn": ("Unlock with Face ID / Passcode", "Desbloquear con Face ID / Código"),
        "press_hold": ("Press & hold to reveal", "Mantén presionado para revelar"),
        "capture_blackout": ("Screen capture detected — Ring 3 brief blacked out.", "Captura de pantalla detectada — informe oculto."),
        "no_briefs_title": ("No Active Ring 3 Briefs", "Sin Informes Anillo 3 Activos"),
        "no_briefs_desc": ("No unexpired briefs are currently assigned to your pod.", "No hay informes vigentes asignados a tu pod."),
    ]
}
