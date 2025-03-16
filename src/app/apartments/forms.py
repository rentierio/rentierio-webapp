from flask_wtf import FlaskForm
from wtforms import StringField, FloatField, IntegerField, SelectField, SubmitField
from wtforms.validators import DataRequired, NumberRange
from app.models import User

class ApartmentForm(FlaskForm):
    """Formulář pro přidání bytu"""
    name = StringField('Název bytu', validators=[DataRequired()])
    address = StringField('Adresa', validators=[DataRequired()])
    rent_amount = FloatField('Výše nájmu (Kč)', validators=[DataRequired(), NumberRange(min=0)])
    due_date = IntegerField('Den splatnosti', validators=[DataRequired(), NumberRange(min=1, max=31)])
    tenant_id = SelectField('Nájemník', coerce=int, choices=[])
    submit = SubmitField('Přidat byt')

    def __init__(self, *args, **kwargs):
        """Dynamicky načte dostupné uživatele po inicializaci formuláře"""
        super().__init__(*args, **kwargs)
        self.tenant_id.choices = [(0, 'Žádný nájemník')] + [
            (u.id, u.username) for u in User.query.all()
        ]
