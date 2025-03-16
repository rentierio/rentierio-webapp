from flask_wtf import FlaskForm
from wtforms import FloatField, SelectField, DateField, SubmitField
from wtforms.validators import DataRequired, NumberRange
from app.models import Apartment

class AddPaymentForm(FlaskForm):
    """Formulář pro přidání platby"""
    apartment_id = SelectField('Bytová jednotka', coerce=int, validators=[DataRequired()])
    amount = FloatField('Částka (Kč)', validators=[DataRequired(), NumberRange(min=0, message="Částka musí být kladná")])
    date_paid = DateField('Datum platby', validators=[DataRequired()])
    submit = SubmitField('Přidat platbu')

    def __init__(self, *args, **kwargs):
        """Dynamicky načte dostupné byty"""
        super().__init__(*args, **kwargs)
        self.apartment_id.choices = [(a.id, f"{a.name} - {a.address}") for a in Apartment.query.all()]
