/// Marcas que acompanham os dados: o que é sigiloso e o que não é confiável.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rotulo {
    /// Categorias de segredo presentes nos dados, uma por bit.
    pub sigilo: u64,
    /// Origens não confiáveis que influenciaram os dados, uma por bit.
    pub contaminacao: u64,
}

impl Rotulo {
    /// Dados públicos e confiáveis.
    pub const LIMPO: Self = Self { sigilo: 0, contaminacao: 0 };

    /// Cria um rótulo com as marcas dadas.
    pub const fn novo(sigilo: u64, contaminacao: u64) -> Self {
        Self { sigilo, contaminacao }
    }

    /// Junta as marcas dos dois lados. Marcas nunca somem.
    pub const fn unir(self, outro: Self) -> Self {
        Self {
            sigilo: self.sigilo | outro.sigilo,
            contaminacao: self.contaminacao | outro.contaminacao,
        }
    }

    /// Diz se o destino aceita todas as marcas da origem.
    pub const fn flui_para(self, destino: Self) -> bool {
        self.sigilo & !destino.sigilo == 0 && self.contaminacao & !destino.contaminacao == 0
    }
}
