//! Actors and their rights (roadmap step 36): `An Owner is an actor and a
//! kind of Editor, held by:` with who holds it, one a line, and `An Editor
//! may create, change and delete a Project of its team.`

use super::*;

impl<'t> Parser<'t> {
    /// `A[n] NAME is an actor [and a kind of NAME]` then `.` or `, held by:`
    /// and the holders.
    pub(super) fn actor(&mut self) -> Result<Decl, Error> {
        self.article()?;
        let name = self.upper("an actor name")?;
        self.word("is")?;
        self.word("an")?;
        self.word("actor")?;
        let general = if self.eat_word("and") {
            self.word("a")?;
            self.word("kind")?;
            self.word("of")?;
            Some(self.upper("the actor it is a kind of")?)
        } else {
            None
        };
        let (holders, description) = if self.at(&Tok::Comma) {
            self.bump();
            self.word("held")?;
            self.word("by")?;
            self.punct(Tok::Colon)?;
            let description = self.description();
            let mut holders = vec![self.holder()?];
            while self.at(&Tok::Dash) {
                holders.push(self.holder()?);
            }
            (holders, description)
        } else {
            self.punct(Tok::Period)?;
            (Vec::new(), self.description())
        };
        Ok(Decl::Actor(Box::new(ActorDecl {
            name,
            general,
            holders,
            description,
        })))
    }

    /// `- every caller`, `- the NAME of a CLASS`, or `- the NAME of each
    /// ELEMENT of the LIST of a CLASS [such that CONDITION]`.
    fn holder(&mut self) -> Result<HolderDecl, Error> {
        self.punct(Tok::Dash)?;
        let pos = self.pos();
        let mut h = HolderDecl {
            pos,
            attribute: None,
            element: None,
            list: None,
            class: None,
            condition: None,
        };
        if self.eat_word("every") {
            self.word("caller")?;
            return Ok(h);
        }
        self.word("the")?;
        h.attribute = Some(self.name_before_of("the attribute that names the caller")?);
        self.word("of")?;
        if self.eat_word("each") {
            h.element = Some(self.element_name()?);
            self.word("of")?;
            self.word("the")?;
            h.list = Some(self.name_before_of("a list attribute")?);
            self.word("of")?;
        }
        self.lower_article()?;
        h.class = Some(self.upper("a class name")?);
        if h.element.is_some() && self.eat_word("such") {
            self.word("that")?;
            h.condition = Some(self.condition()?);
        }
        Ok(h)
    }

    /// `A[n] ACTOR may ACTIONS a CLASS [of its END].` or `A[n] ACTOR may
    /// query the QUERY [of its END] [with the caller as the PARAMETER].`
    pub(super) fn right(&mut self) -> Result<Decl, Error> {
        self.article()?;
        let actor = self.upper("an actor name")?;
        self.word("may")?;
        let mut r = RightDecl {
            actor,
            actions: Vec::new(),
            class: None,
            owner_end: None,
            query: None,
            caller: None,
            description: None,
        };
        if self.is_word("query") && self.is_word_at(1, "the") {
            self.bump();
            self.bump();
            let mut q = self.name("a query name")?;
            // A name may hold an `of` (`the memberships of user`); `of its`
            // ends it, and the words after are the end's.
            let its = q.words.windows(2).position(|w| w == ["of", "its"]);
            if let Some(k) = its.filter(|&k| k > 0) {
                let words = q.words.split_off(k).split_off(2);
                if words.is_empty() {
                    return self.error("an association end name");
                }
                let pos = self.tokens[self.i - words.len()].pos;
                r.owner_end = Some(Name { words, pos });
            }
            r.query = Some(q);
            if self.eat_word("with") {
                self.word("the")?;
                self.word("caller")?;
                self.word("as")?;
                self.word("the")?;
                r.caller = Some(self.name("a parameter name")?);
            }
        } else {
            // `create, change and delete`: commas, then `and` before the
            // last.
            r.actions
                .push(self.name("an action (create, read, change, delete or an event)")?);
            if self.at(&Tok::Comma) || self.is_word("and") {
                while self.at(&Tok::Comma) {
                    self.bump();
                    r.actions.push(self.name("an action")?);
                }
                self.word("and")?;
                r.actions.push(self.name("an action")?);
            }
            self.lower_article()?;
            r.class = Some(self.upper("a class name")?);
            if self.eat_word("of") {
                self.word("its")?;
                r.owner_end = Some(self.name("an association end name")?);
            }
        }
        self.punct(Tok::Period)?;
        r.description = self.description();
        Ok(Decl::Right(Box::new(r)))
    }
}
