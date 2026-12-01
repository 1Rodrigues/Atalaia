//! A mesa é instalada uma vez; o acesso ao painel depende da conta Windows atual.
//! A identidade vem do Windows, nunca de USERNAME ou de um campo digitado no app.

#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
enum Acao {
    Painel,
    Administracao,
}

#[cfg(any(windows, test))]
fn acao(argumentos: &[String]) -> Acao {
    if argumentos.iter().any(|a| {
        matches!(
            a.as_str(),
            "--preparar-mesa" | "--pareamento" | "--diagnostico"
        )
    }) {
        Acao::Administracao
    } else {
        Acao::Painel
    }
}

#[cfg(any(windows, test))]
fn validar(usuario: Option<&str>, administrador: bool, acao: Acao) -> Result<(), String> {
    match acao {
        Acao::Administracao if administrador => Ok(()),
        Acao::Administracao => Err("A preparação, o pareamento e o diagnóstico da mesa exigem execução como administrador.".into()),
        Acao::Painel if usuario.is_some_and(atalaia_central::matricula_de_professor) => Ok(()),
        Acao::Painel => Err("O painel é destinado aos professores. Entre no Windows com sua matrícula de 7 dígitos para abrir o Atalaia.".into()),
    }
}

pub fn conferir(argumentos: &[String]) -> Result<(), String> {
    #[cfg(windows)]
    {
        let usuario = windows::usuario();
        validar(
            usuario.as_deref(),
            windows::administrador(),
            acao(argumentos),
        )
    }
    #[cfg(not(windows))]
    {
        // Ubuntu usa as permissões do grupo atalaia configuradas na preparação da mesa.
        let _ = argumentos;
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn GetUserNameW(buffer: *mut u16, tamanho: *mut u32) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn IsUserAnAdmin() -> i32;
    }

    pub fn usuario() -> Option<String> {
        // UNLEN (256) + terminador. GetUserNameW retorna o nome da conta autenticada.
        let mut buffer = [0u16; 257];
        let mut tamanho = buffer.len() as u32;
        if unsafe { GetUserNameW(buffer.as_mut_ptr(), &mut tamanho) } == 0 {
            return None;
        }
        let fim = usize::try_from(tamanho).ok()?.checked_sub(1)?;
        String::from_utf16(buffer.get(..fim)?).ok()
    }

    pub fn administrador() -> bool {
        // Com UAC, a associação ao grupo precisa estar habilitada no token elevado.
        unsafe { IsUserAnAdmin() != 0 }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn painel_exige_matricula_da_conta_windows_inclusive_para_administrador() {
        for admin in [false, true] {
            for usuario in ["1234567", "0123456"] {
                assert!(validar(Some(usuario), admin, Acao::Painel).is_ok());
            }
            for usuario in [
                None,
                Some("20251094040004"),
                Some("tecnico"),
                Some("professor"),
                Some("123456a"),
            ] {
                assert!(validar(usuario, admin, Acao::Painel).is_err());
            }
        }
    }

    #[test]
    fn tecnico_prepara_a_mesa_somente_com_elevacao() {
        for comando in ["--preparar-mesa", "--pareamento", "--diagnostico"] {
            let argumentos = vec!["atalaia.exe".into(), comando.into()];
            assert!(validar(Some("tecnico"), true, acao(&argumentos)).is_ok());
            assert!(validar(Some("1234567"), false, acao(&argumentos)).is_err());
            assert!(validar(Some("20251094040004"), false, acao(&argumentos)).is_err());
        }
    }

    #[test]
    fn argumentos_de_interface_nao_liberam_conta_de_aluno() {
        for argumentos in [
            vec!["atalaia.exe".into()],
            vec!["atalaia.exe".into(), "--demonstracao".into()],
        ] {
            assert!(validar(Some("20251094040004"), false, acao(&argumentos)).is_err());
        }
    }
}
